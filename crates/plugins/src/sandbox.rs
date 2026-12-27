use rquickjs::allocator::{Allocator, RustAllocator};
use rquickjs::function::Rest;
use rquickjs::{
    ArrayBuffer, CatchResultExt, CaughtError, Context, Ctx, Exception, Function, IntoJs,
    JsLifetime, Module, Object, Runtime, TypedArray, Value,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use crate::hooks::{self, canonical, HookEntry};
use crate::lifecycle::{DisposerAction, PluginState};
use crate::manifest::{InjectSpec, Permission, PluginManifest};
use crate::{sha256_hex, tz_convert, KernelShared, PluginError};

const MAX_DISPATCH_DEPTH: u32 = 16;
const MAX_READ_SLICE_BYTES: usize = 4 * 1024 * 1024;

struct ActiveFrame {
    plugin_id: String,
    ctx_ptr: *const (),
    max_exec_ms: u64,
    max_memory_mb: u32,
    deadline_state: Arc<Mutex<DeadlineState>>,
}

thread_local! {
    static ACTIVE_CTX_STACK: RefCell<Vec<ActiveFrame>> = const { RefCell::new(Vec::new()) };
    static DISPATCH_DEPTH: Cell<u32> = const { Cell::new(0) };
    static EXEC_LOCK_DEPTH: Cell<u32> = const { Cell::new(0) };
    static DEFERRED_TEARDOWNS: RefCell<Vec<(String, PluginState, Option<String>)>> = const { RefCell::new(Vec::new()) };
}

struct DispatchDepthGuard;

impl DispatchDepthGuard {
    fn try_enter() -> Option<Self> {
        DISPATCH_DEPTH.with(|d| {
            let cur = d.get();
            if cur >= MAX_DISPATCH_DEPTH {
                None
            } else {
                d.set(cur + 1);
                Some(Self)
            }
        })
    }
}

impl Drop for DispatchDepthGuard {
    fn drop(&mut self) {
        DISPATCH_DEPTH.with(|d| {
            d.set(d.get().saturating_sub(1));
        });
    }
}

pub(crate) fn exec_lock_depth() -> u32 {
    EXEC_LOCK_DEPTH.with(|d| d.get())
}

pub(crate) fn enter_exec_lock() {
    EXEC_LOCK_DEPTH.with(|d| d.set(d.get() + 1));
}

pub(crate) fn leave_exec_lock() {
    EXEC_LOCK_DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
}

pub(crate) fn queue_deferred_teardown(
    plugin_id: String,
    final_state: PluginState,
    fault_error: Option<String>,
) {
    DEFERRED_TEARDOWNS.with(|q| {
        let mut q = q.borrow_mut();
        if let Some(existing) = q.iter_mut().find(|(id, _, _)| id == &plugin_id) {
            if fault_error.is_some() && existing.2.is_none() {
                existing.1 = final_state;
                existing.2 = fault_error;
            }
            return;
        }
        q.push((plugin_id, final_state, fault_error));
    });
}

pub(crate) fn take_deferred_teardowns() -> Vec<(String, PluginState, Option<String>)> {
    DEFERRED_TEARDOWNS.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

struct ActiveCtxGuard;

impl ActiveCtxGuard {
    fn push(
        plugin_id: &str,
        ctx: &Ctx<'_>,
        max_exec_ms: u64,
        max_memory_mb: u32,
        deadline_state: Arc<Mutex<DeadlineState>>,
    ) -> Self {
        let ctx_ptr = (ctx as *const Ctx<'_>).cast::<()>();
        ACTIVE_CTX_STACK.with(|s| {
            s.borrow_mut().push(ActiveFrame {
                plugin_id: plugin_id.to_string(),
                ctx_ptr,
                max_exec_ms,
                max_memory_mb,
                deadline_state,
            });
        });
        Self
    }
}

impl Drop for ActiveCtxGuard {
    fn drop(&mut self) {
        ACTIVE_CTX_STACK.with(|s| {
            s.borrow_mut().pop();
        });
    }
}

pub(crate) fn is_active_on_current_thread(plugin_id: &str) -> bool {
    ACTIVE_CTX_STACK.with(|s| s.borrow().iter().any(|f| f.plugin_id == plugin_id))
}

fn active_frame_for(
    plugin_id: &str,
) -> Result<(*const (), u64, u32, Arc<Mutex<DeadlineState>>), PluginError> {
    ACTIVE_CTX_STACK
        .with(|s| {
            s.borrow()
                .iter()
                .rev()
                .find(|f| f.plugin_id == plugin_id)
                .map(|f| (f.ctx_ptr, f.max_exec_ms, f.max_memory_mb, f.deadline_state.clone()))
        })
        .ok_or_else(|| PluginError::NotActive(plugin_id.to_string()))
}

pub(crate) fn invoke_reentrant_callback(
    plugin_id: &str,
    cb_ref: u64,
    arg: serde_json::Value,
) -> Result<serde_json::Value, PluginError> {
    let (ptr, max_exec_ms, max_memory_mb, deadline_state) = active_frame_for(plugin_id)?;
    let _dl = DeadlineGuard::arm_or_tighten(&deadline_state, max_exec_ms, plugin_id)?;
    let ctx: &Ctx<'_> = unsafe { &*ptr.cast::<Ctx<'_>>() };
    call_stored_callback(
        ctx,
        plugin_id,
        cb_ref,
        arg,
        (max_exec_ms, max_memory_mb, &deadline_state),
    )
}

pub(crate) fn invoke_reentrant_service_method(
    provider_id: &str,
    service_name: &str,
    method: &str,
    args: Vec<serde_json::Value>,
) -> Result<serde_json::Value, PluginError> {
    let (ptr, max_exec_ms, max_memory_mb, deadline_state) = active_frame_for(provider_id)?;
    let _dl = DeadlineGuard::arm_or_tighten(&deadline_state, max_exec_ms, provider_id)?;
    let ctx: &Ctx<'_> = unsafe { &*ptr.cast::<Ctx<'_>>() };
    call_stored_service_method(
        ctx,
        provider_id,
        service_name,
        method,
        args,
        (max_exec_ms, max_memory_mb, &deadline_state),
    )
}

#[derive(Default)]
struct SandboxTables<'js> {
    next_ref: u64,
    callbacks: HashMap<u64, Function<'js>>,
    disposers: HashMap<u64, Function<'js>>,
    services: HashMap<String, Object<'js>>,
}

struct SandboxUserData<'js> {
    tables: RefCell<SandboxTables<'js>>,
    last_host_error: RefCell<Option<PluginError>>,
    shared: Weak<KernelShared>,
}

unsafe impl<'js> JsLifetime<'js> for SandboxUserData<'js> {
    type Changed<'to> = SandboxUserData<'to>;
}

#[derive(Default)]
struct DeadlineState {
    deadline: Option<Instant>,
    timed_out: bool,
    oom_hit: Arc<AtomicBool>,
}

struct TrackedAllocator {
    used: AtomicUsize,
    limit: usize,
    oom_hit: Arc<AtomicBool>,
}

impl TrackedAllocator {
    fn new(limit: usize, oom_hit: Arc<AtomicBool>) -> Self {
        Self {
            used: AtomicUsize::new(0),
            limit,
            oom_hit,
        }
    }

    fn try_reserve(&self, bytes: usize) -> bool {
        let mut cur = self.used.load(Ordering::Relaxed);
        loop {
            let Some(next) = cur.checked_add(bytes) else {
                self.oom_hit.store(true, Ordering::Release);
                return false;
            };
            if next > self.limit {
                self.oom_hit.store(true, Ordering::Release);
                return false;
            }
            match self.used.compare_exchange_weak(cur, next, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => return true,
                Err(actual) => cur = actual,
            }
        }
    }
}

unsafe impl Allocator for TrackedAllocator {
    fn alloc(&mut self, size: usize) -> *mut u8 {
        if !self.try_reserve(size) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.alloc(size);
        if ptr.is_null() {
            self.used.fetch_sub(size, Ordering::AcqRel);
            self.oom_hit.store(true, Ordering::Release);
            return std::ptr::null_mut();
        }
        let actual = unsafe { RustAllocator::usable_size(ptr) };
        if actual > size {
            self.used.fetch_add(actual - size, Ordering::AcqRel);
        } else if size > actual {
            self.used.fetch_sub(size - actual, Ordering::AcqRel);
        }
        ptr
    }

    fn calloc(&mut self, count: usize, size: usize) -> *mut u8 {
        if count == 0 || size == 0 {
            return std::ptr::null_mut();
        }
        let Some(total) = count.checked_mul(size) else {
            self.oom_hit.store(true, Ordering::Release);
            return std::ptr::null_mut();
        };
        if !self.try_reserve(total) {
            return std::ptr::null_mut();
        }
        let ptr = RustAllocator.calloc(count, size);
        if ptr.is_null() {
            self.used.fetch_sub(total, Ordering::AcqRel);
            self.oom_hit.store(true, Ordering::Release);
            return std::ptr::null_mut();
        }
        let actual = unsafe { RustAllocator::usable_size(ptr) };
        if actual > total {
            self.used.fetch_add(actual - total, Ordering::AcqRel);
        } else if total > actual {
            self.used.fetch_sub(total - actual, Ordering::AcqRel);
        }
        ptr
    }

    unsafe fn dealloc(&mut self, ptr: *mut u8) {
        if ptr.is_null() {
            return;
        }
        let sz = RustAllocator::usable_size(ptr);
        self.used.fetch_sub(sz, Ordering::AcqRel);
        RustAllocator.dealloc(ptr);
    }

    unsafe fn realloc(&mut self, ptr: *mut u8, new_size: usize) -> *mut u8 {
        if ptr.is_null() {
            return self.alloc(new_size);
        }
        let old_sz = RustAllocator::usable_size(ptr);
        if new_size > old_sz {
            let delta = new_size - old_sz;
            if !self.try_reserve(delta) {
                return std::ptr::null_mut();
            }
        }
        let new_ptr = RustAllocator.realloc(ptr, new_size);
        if new_ptr.is_null() {
            if new_size > old_sz {
                self.used.fetch_sub(new_size - old_sz, Ordering::AcqRel);
            }
            self.oom_hit.store(true, Ordering::Release);
            return std::ptr::null_mut();
        }
        let actual_new = RustAllocator::usable_size(new_ptr);
        let accounted = old_sz.max(new_size);
        if actual_new > accounted {
            self.used.fetch_add(actual_new - accounted, Ordering::AcqRel);
        } else if accounted > actual_new {
            self.used.fetch_sub(accounted - actual_new, Ordering::AcqRel);
        }
        new_ptr
    }

    unsafe fn usable_size(ptr: *mut u8) -> usize {
        RustAllocator::usable_size(ptr)
    }
}

struct DeadlineGuard {
    state: Arc<Mutex<DeadlineState>>,
    prev_deadline: Option<Instant>,
}

impl DeadlineGuard {
    fn arm(state: &Arc<Mutex<DeadlineState>>, max_exec_ms: u64) -> Self {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        let prev_deadline = g.deadline;
        let target = Instant::now() + Duration::from_millis(max_exec_ms);
        if let Some(existing) = prev_deadline {
            // Nested call on the same sandbox: never extend deadline or clear fault flags.
            g.deadline = Some(existing.min(target));
        } else {
            g.deadline = Some(target);
            g.timed_out = false;
            g.oom_hit.store(false, Ordering::Release);
        }
        Self {
            state: state.clone(),
            prev_deadline,
        }
    }

    fn arm_or_tighten(
        state: &Arc<Mutex<DeadlineState>>,
        max_exec_ms: u64,
        plugin_id: &str,
    ) -> Result<Self, PluginError> {
        let mut g = state.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let prev_deadline = g.deadline;
        if let Some(existing) = prev_deadline {
            if g.timed_out || now >= existing {
                g.timed_out = true;
                return Err(PluginError::Timeout {
                    plugin_id: plugin_id.to_string(),
                    max_exec_ms,
                });
            }
            g.deadline = Some(existing.min(now + Duration::from_millis(max_exec_ms)));
        } else {
            g.deadline = Some(now + Duration::from_millis(max_exec_ms));
            g.timed_out = false;
            g.oom_hit.store(false, Ordering::Release);
        }
        Ok(Self {
            state: state.clone(),
            prev_deadline,
        })
    }
}

impl Drop for DeadlineGuard {
    fn drop(&mut self) {
        let mut g = self.state.lock().unwrap_or_else(|e| e.into_inner());
        g.deadline = self.prev_deadline;
    }
}

pub struct PluginSandbox {
    plugin_id: String,
    manifest: PluginManifest,
    runtime: Runtime,
    context: Context,
    deadline_state: Arc<Mutex<DeadlineState>>,
}

impl PluginSandbox {
    pub(crate) fn create_and_apply(
        manifest: PluginManifest,
        main_js: &str,
        shared: Weak<KernelShared>,
    ) -> Result<Self, PluginError> {
        let mem_limit = (manifest.limits.max_memory_mb as usize) * 1024 * 1024;
        let oom_hit = Arc::new(AtomicBool::new(false));
        let rt = Runtime::new_with_alloc(TrackedAllocator::new(mem_limit, oom_hit.clone()))
            .map_err(|e| PluginError::JsException {
                plugin_id: manifest.id.clone(),
                message: format!("failed to create QuickJS runtime: {e}"),
            })?;

        let deadline_state = Arc::new(Mutex::new(DeadlineState {
            deadline: None,
            timed_out: false,
            oom_hit,
        }));
        {
            let ds = deadline_state.clone();
            rt.set_interrupt_handler(Some(Box::new(move || {
                let mut g = ds.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(dl) = g.deadline {
                    if Instant::now() >= dl {
                        g.timed_out = true;
                        return true;
                    }
                }
                false
            })));
        }

        let context = Context::full(&rt).map_err(|e| PluginError::JsException {
            plugin_id: manifest.id.clone(),
            message: format!("failed to create QuickJS context: {e}"),
        })?;

        let plugin_id = manifest.id.clone();
        let max_exec_ms = manifest.limits.max_exec_ms;
        let max_memory_mb = manifest.limits.max_memory_mb;

        let apply_res = {
            let _dl = DeadlineGuard::arm(&deadline_state, max_exec_ms);
            context.with(|ctx| -> Result<(), PluginError> {
                let _active = ActiveCtxGuard::push(
                    &plugin_id,
                    &ctx,
                    max_exec_ms,
                    max_memory_mb,
                    deadline_state.clone(),
                );
                ctx.store_userdata(SandboxUserData {
                    tables: RefCell::new(SandboxTables::default()),
                    last_host_error: RefCell::new(None),
                    shared: shared.clone(),
                })
                .map_err(|e| PluginError::JsException {
                    plugin_id: plugin_id.clone(),
                    message: format!("userdata error: {e:?}"),
                })?;

                install_globals(&ctx, &plugin_id, &shared).map_err(|e| {
                    classify_js_error(&ctx, e, &plugin_id, max_exec_ms, max_memory_mb, &deadline_state)
                })?;

                let ctx_obj = build_ctx_object(&ctx, &plugin_id, &shared).map_err(|e| {
                    classify_js_error(&ctx, e, &plugin_id, max_exec_ms, max_memory_mb, &deadline_state)
                })?;

                // Evaluate as ES module (`export default function apply(ctx) { ... }`)
                let module_name = format!("{plugin_id}/main.js");
                let declared = Module::declare(ctx.clone(), module_name, main_js)
                    .catch(&ctx)
                    .map_err(|e| {
                        classify_caught(
                            &ctx,
                            e,
                            &plugin_id,
                            max_exec_ms,
                            max_memory_mb,
                            &deadline_state,
                        )
                    })?;

                let (evaluated, promise) = declared.eval().catch(&ctx).map_err(|e| {
                    classify_caught(
                        &ctx,
                        e,
                        &plugin_id,
                        max_exec_ms,
                        max_memory_mb,
                        &deadline_state,
                    )
                })?;

                promise.finish::<()>().catch(&ctx).map_err(|e| {
                    classify_caught(
                        &ctx,
                        e,
                        &plugin_id,
                        max_exec_ms,
                        max_memory_mb,
                        &deadline_state,
                    )
                })?;

                let apply_fn: Function = evaluated.get("default").catch(&ctx).map_err(|e| {
                    classify_caught(
                        &ctx,
                        e,
                        &plugin_id,
                        max_exec_ms,
                        max_memory_mb,
                        &deadline_state,
                    )
                })?;

                let ret: Value = apply_fn.call((ctx_obj,)).catch(&ctx).map_err(|e| {
                    classify_caught(
                        &ctx,
                        e,
                        &plugin_id,
                        max_exec_ms,
                        max_memory_mb,
                        &deadline_state,
                    )
                })?;

                // Guard against async apply() returning a Promise (silently swallows rejections & drops disposer)
                if ret.is_promise() {
                    return Err(PluginError::JsException {
                        plugin_id: plugin_id.clone(),
                        message: "async apply(ctx) returning a Promise is not supported; use synchronous apply(ctx)".into(),
                    });
                }
                // If `apply(ctx)` returned a disposer function, register it on the LIFO EffectStack
                if let Some(disp_fn) = ret.into_function() {
                    let effect_id = store_disposer(&ctx, disp_fn);
                    if let Some(sh) = shared.upgrade() {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(lc) = inner.lifecycles.get_mut(&plugin_id) {
                            lc.effects.push(DisposerAction::JsEffect { effect_id });
                        }
                    }
                }

                Ok(())
            })
        };

        apply_res?;

        Ok(Self {
            plugin_id,
            manifest,
            runtime: rt,
            context,
            deadline_state,
        })
    }

    pub fn heap_bytes(&self) -> u64 {
        let usage = self.runtime.memory_usage();
        usage.memory_used_size.max(0) as u64
    }

    pub fn invoke_callback(
        &self,
        cb_ref: u64,
        arg: serde_json::Value,
    ) -> Result<serde_json::Value, PluginError> {
        let _dl = DeadlineGuard::arm(&self.deadline_state, self.manifest.limits.max_exec_ms);
        self.context.with(|ctx| {
            let _active = ActiveCtxGuard::push(
                &self.plugin_id,
                &ctx,
                self.manifest.limits.max_exec_ms,
                self.manifest.limits.max_memory_mb,
                self.deadline_state.clone(),
            );
            call_stored_callback(
                &ctx,
                &self.plugin_id,
                cb_ref,
                arg,
                (
                    self.manifest.limits.max_exec_ms,
                    self.manifest.limits.max_memory_mb,
                    &self.deadline_state,
                ),
            )
        })
    }

    pub fn remove_callback(&self, cb_ref: u64) {
        self.context.with(|ctx| {
            if let Some(ud) = ctx.userdata::<SandboxUserData>() {
                ud.tables.borrow_mut().callbacks.remove(&cb_ref);
            }
        });
    }

    pub fn run_disposer(&self, effect_id: u64) -> Result<(), PluginError> {
        let _dl = DeadlineGuard::arm(&self.deadline_state, self.manifest.limits.max_exec_ms);
        self.context.with(|ctx| {
            let _active = ActiveCtxGuard::push(
                &self.plugin_id,
                &ctx,
                self.manifest.limits.max_exec_ms,
                self.manifest.limits.max_memory_mb,
                self.deadline_state.clone(),
            );
            let disp_opt = ctx
                .userdata::<SandboxUserData>()
                .and_then(|ud| ud.tables.borrow_mut().disposers.remove(&effect_id));
            let Some(disp) = disp_opt else {
                return Ok(());
            };
            disp.call::<_, ()>(()).catch(&ctx).map_err(|e| {
                classify_caught(
                    &ctx,
                    e,
                    &self.plugin_id,
                    self.manifest.limits.max_exec_ms,
                    self.manifest.limits.max_memory_mb,
                    &self.deadline_state,
                )
            })
        })
    }

    pub fn call_service_method(
        &self,
        service_name: &str,
        method: &str,
        args: Vec<serde_json::Value>,
    ) -> Result<serde_json::Value, PluginError> {
        let _dl = DeadlineGuard::arm(&self.deadline_state, self.manifest.limits.max_exec_ms);
        self.context.with(|ctx| {
            let _active = ActiveCtxGuard::push(
                &self.plugin_id,
                &ctx,
                self.manifest.limits.max_exec_ms,
                self.manifest.limits.max_memory_mb,
                self.deadline_state.clone(),
            );
            call_stored_service_method(
                &ctx,
                &self.plugin_id,
                service_name,
                method,
                args,
                (
                    self.manifest.limits.max_exec_ms,
                    self.manifest.limits.max_memory_mb,
                    &self.deadline_state,
                ),
            )
        })
    }
}

fn call_stored_callback(
    ctx: &Ctx<'_>,
    plugin_id: &str,
    cb_ref: u64,
    arg: serde_json::Value,
    limits: (u64, u32, &Arc<Mutex<DeadlineState>>),
) -> Result<serde_json::Value, PluginError> {
    let (max_exec_ms, max_memory_mb, deadline_state) = limits;
    let func = ctx
        .userdata::<SandboxUserData>()
        .and_then(|ud| ud.tables.borrow().callbacks.get(&cb_ref).cloned());
    let Some(func) = func else {
        return Ok(serde_json::Value::Null);
    };

    let js_arg = json_to_js(ctx, &arg)
        .map_err(|e| classify_js_error(ctx, e, plugin_id, max_exec_ms, max_memory_mb, deadline_state))?;

    let res: Result<Value, _> = if arg.is_null() {
        func.call(()).catch(ctx)
    } else {
        func.call((js_arg,)).catch(ctx)
    };

    match res {
        Ok(val) => {
            if val.is_promise() {
                return Err(PluginError::JsException {
                    plugin_id: plugin_id.to_string(),
                    message: "async callback returning a Promise is not supported inside synchronous hook/filter/interceptor".into(),
                });
            }
            // Drain microtasks if any promise callbacks were queued
            drain_jobs(ctx);
            if deadline_state.lock().unwrap_or_else(|e| e.into_inner()).timed_out {
                return Err(PluginError::Timeout {
                    plugin_id: plugin_id.to_string(),
                    max_exec_ms,
                });
            }
            js_to_json(ctx, val)
                .map_err(|e| classify_js_error(ctx, e, plugin_id, max_exec_ms, max_memory_mb, deadline_state))
        }
        Err(caught) => Err(classify_caught(
            ctx,
            caught,
            plugin_id,
            max_exec_ms,
            max_memory_mb,
            deadline_state,
        )),
    }
}

fn call_stored_service_method(
    ctx: &Ctx<'_>,
    provider_id: &str,
    service_name: &str,
    method: &str,
    args: Vec<serde_json::Value>,
    limits: (u64, u32, &Arc<Mutex<DeadlineState>>),
) -> Result<serde_json::Value, PluginError> {
    let (max_exec_ms, max_memory_mb, deadline_state) = limits;
    let svc_obj = ctx
        .userdata::<SandboxUserData>()
        .and_then(|ud| ud.tables.borrow().services.get(service_name).cloned())
        .ok_or_else(|| PluginError::ServiceNotFound(service_name.to_string()))?;

    let func: Function = svc_obj
        .get(method)
        .map_err(|e| classify_js_error(ctx, e, provider_id, max_exec_ms, max_memory_mb, deadline_state))?;

    let mut js_args = Vec::with_capacity(args.len());
    for a in &args {
        js_args.push(
            json_to_js(ctx, a).map_err(|e| {
                classify_js_error(ctx, e, provider_id, max_exec_ms, max_memory_mb, deadline_state)
            })?,
        );
    }

    let mut rargs = rquickjs::function::Args::new(ctx.clone(), js_args.len());
    rargs.push_args(js_args).map_err(|e| {
        classify_js_error(ctx, e, provider_id, max_exec_ms, max_memory_mb, deadline_state)
    })?;
    rargs.this(svc_obj).map_err(|e| {
        classify_js_error(ctx, e, provider_id, max_exec_ms, max_memory_mb, deadline_state)
    })?;

    let res: Result<Value, _> = func.call_arg(rargs).catch(ctx);
    match res {
        Ok(val) => {
            drain_jobs(ctx);
            if deadline_state.lock().unwrap_or_else(|e| e.into_inner()).timed_out {
                return Err(PluginError::Timeout {
                    plugin_id: provider_id.to_string(),
                    max_exec_ms,
                });
            }
            if val.is_promise() {
                return Err(PluginError::JsException {
                    plugin_id: provider_id.to_string(),
                    message: "service methods must be synchronous (Promise return not supported)".into(),
                });
            }
            js_to_json(ctx, val).map_err(|e| {
                classify_js_error(ctx, e, provider_id, max_exec_ms, max_memory_mb, deadline_state)
            })
        }
        Err(caught) => Err(classify_caught(
            ctx,
            caught,
            provider_id,
            max_exec_ms,
            max_memory_mb,
            deadline_state,
        )),
    }
}

fn drain_jobs(ctx: &Ctx<'_>) {
    while ctx.execute_pending_job() {}
}

fn store_callback<'js>(ctx: &Ctx<'js>, func: Function<'js>) -> u64 {
    let ud = ctx.userdata::<SandboxUserData>().expect("userdata");
    let mut tables = ud.tables.borrow_mut();
    tables.next_ref += 1;
    let id = tables.next_ref;
    tables.callbacks.insert(id, func);
    id
}

fn store_disposer<'js>(ctx: &Ctx<'js>, func: Function<'js>) -> u64 {
    let ud = ctx.userdata::<SandboxUserData>().expect("userdata");
    let mut tables = ud.tables.borrow_mut();
    tables.next_ref += 1;
    let id = tables.next_ref;
    tables.disposers.insert(id, func);
    id
}

fn set_host_err_and_throw<'js>(ctx: &Ctx<'js>, err: PluginError) -> rquickjs::Error {
    let msg = err.to_string();
    if let Some(ud) = ctx.userdata::<SandboxUserData>() {
        *ud.last_host_error.borrow_mut() = Some(err);
    }
    Exception::throw_message(ctx, &msg)
}

fn clear_last_host_error(ctx: &Ctx<'_>) {
    if let Some(ud) = ctx.userdata::<SandboxUserData>() {
        *ud.last_host_error.borrow_mut() = None;
    }
}

fn upgrade_shared(ctx: &Ctx<'_>) -> Result<Arc<KernelShared>, rquickjs::Error> {
    let ud = ctx
        .userdata::<SandboxUserData>()
        .ok_or_else(|| Exception::throw_message(ctx, "sandbox userdata missing"))?;
    ud.shared
        .upgrade()
        .ok_or_else(|| Exception::throw_message(ctx, "PluginKernel dropped"))
}

fn check_perm(ctx: &Ctx<'_>, plugin_id: &str, perm: Permission) -> Result<Arc<KernelShared>, rquickjs::Error> {
    let shared = upgrade_shared(ctx)?;
    if let Err(err) = shared.check_permission(plugin_id, perm) {
        return Err(set_host_err_and_throw(ctx, err));
    }
    Ok(shared)
}

fn runtime_used_bytes(ctx: &Ctx<'_>) -> u64 {
    let mut stats = std::mem::MaybeUninit::<rquickjs::qjs::JSMemoryUsage>::uninit();
    unsafe {
        let rt = rquickjs::qjs::JS_GetRuntime(ctx.as_raw().as_ptr());
        rquickjs::qjs::JS_ComputeMemoryUsage(rt, stats.as_mut_ptr());
        stats.assume_init().memory_used_size.max(0) as u64
    }
}

fn classify_js_error(
    ctx: &Ctx<'_>,
    err: rquickjs::Error,
    plugin_id: &str,
    max_exec_ms: u64,
    max_memory_mb: u32,
    deadline_state: &Arc<Mutex<DeadlineState>>,
) -> PluginError {
    if deadline_state.lock().unwrap_or_else(|e| e.into_inner()).timed_out {
        return PluginError::Timeout {
            plugin_id: plugin_id.to_string(),
            max_exec_ms,
        };
    }
    if let Some(ud) = ctx.userdata::<SandboxUserData>() {
        if let Some(host_err) = ud.last_host_error.borrow_mut().take() {
            return host_err;
        }
    }
    let is_alloc = matches!(err, rquickjs::Error::Allocation);
    let oom_flagged = deadline_state.lock().unwrap_or_else(|e| e.into_inner()).oom_hit.load(Ordering::Acquire);
    let msg = err.to_string();
    if is_alloc || oom_flagged || msg.to_ascii_lowercase().contains("out of memory") {
        return PluginError::MemoryExceeded {
            plugin_id: plugin_id.to_string(),
            max_memory_mb,
        };
    }
    PluginError::JsException {
        plugin_id: plugin_id.to_string(),
        message: msg,
    }
}

fn classify_caught(
    ctx: &Ctx<'_>,
    caught: CaughtError<'_>,
    plugin_id: &str,
    max_exec_ms: u64,
    max_memory_mb: u32,
    deadline_state: &Arc<Mutex<DeadlineState>>,
) -> PluginError {
    if deadline_state.lock().unwrap_or_else(|e| e.into_inner()).timed_out {
        return PluginError::Timeout {
            plugin_id: plugin_id.to_string(),
            max_exec_ms,
        };
    }
    if let Some(ud) = ctx.userdata::<SandboxUserData>() {
        if let Some(host_err) = ud.last_host_error.borrow_mut().take() {
            return host_err;
        }
    }
    let oom_flagged = deadline_state.lock().unwrap_or_else(|e| e.into_inner()).oom_hit.load(Ordering::Acquire);
    let is_alloc = matches!(caught, CaughtError::Error(rquickjs::Error::Allocation));
    let is_null_oom = match &caught {
        CaughtError::Value(val) if val.is_null() => {
            let limit_bytes = u64::from(max_memory_mb) * 1024 * 1024;
            oom_flagged || runtime_used_bytes(ctx) >= limit_bytes / 2
        }
        _ => false,
    };
    let msg = format_caught_error(caught);
    let lower = msg.to_ascii_lowercase();
    if is_alloc || is_null_oom || lower.contains("out of memory") {
        return PluginError::MemoryExceeded {
            plugin_id: plugin_id.to_string(),
            max_memory_mb,
        };
    }
    if msg.contains("PermissionDenied:") {
        return PluginError::PermissionDenied {
            plugin_id: plugin_id.to_string(),
            permission: msg,
        };
    }
    PluginError::JsException {
        plugin_id: plugin_id.to_string(),
        message: msg,
    }
}

fn format_caught_error(caught: CaughtError<'_>) -> String {
    match caught {
        CaughtError::Error(e) => e.to_string(),
        CaughtError::Exception(ex) => {
            let msg = ex.message().unwrap_or_default();
            let stack = ex.stack().unwrap_or_default();
            if stack.is_empty() {
                msg
            } else {
                format!("{msg}\n{stack}")
            }
        }
        CaughtError::Value(v) => format!("{v:?}"),
    }
}

fn install_globals<'js>(
    ctx: &Ctx<'js>,
    plugin_id: &str,
    shared: &Weak<KernelShared>,
) -> rquickjs::Result<()> {
    let globals = ctx.globals();

    // Ensure deny-by-default network/node globals do not exist
    for forbidden in ["fetch", "XMLHttpRequest", "fs", "process", "require"] {
        let _ = globals.remove(forbidden);
    }

    // console.{log,warn,error} routed to Inspector ring buffer
    let console = Object::new(ctx.clone())?;
    for (js_name, level) in [("log", "info"), ("warn", "warn"), ("error", "error")] {
        let pid = plugin_id.to_string();
        let sh = shared.clone();
        let lvl = level.to_string();
        let f = Function::new(ctx.clone(), move |c: Ctx<'js>, args: Rest<Value<'js>>| {
            let mut parts = Vec::with_capacity(args.0.len());
            for v in args.0 {
                parts.push(js_val_to_log_string(&c, v));
            }
            if let Some(s) = sh.upgrade() {
                s.push_log(&pid, &lvl, parts.join(" "));
            }
            Ok::<(), rquickjs::Error>(())
        })?;
        console.set(js_name, f)?;
    }
    globals.set("console", console)?;

    // UTF-8 TextEncoder / TextDecoder
    let encode_fn = Function::new(ctx.clone(), |c: Ctx<'js>, text: String| {
        TypedArray::<u8>::new(c, text.into_bytes())
    })?;
    globals.set("__cr_utf8_encode", encode_fn)?;

    let decode_fn = Function::new(ctx.clone(), |c: Ctx<'js>, val: Value<'js>| {
        let bytes = extract_bytes(&c, val)?;
        Ok::<String, rquickjs::Error>(String::from_utf8_lossy(&bytes).into_owned())
    })?;
    globals.set("__cr_utf8_decode", decode_fn)?;

    ctx.eval::<(), _>(
        r#"
        ((enc, dec) => {
            globalThis.TextEncoder = class TextEncoder {
                constructor() { this.encoding = "utf-8"; }
                encode(str = "") { return enc(String(str)); }
            };
            globalThis.TextDecoder = class TextDecoder {
                constructor(label = "utf-8") { this.encoding = String(label).toLowerCase(); }
                decode(input) {
                    if (!input) return "";
                    return dec(input);
                }
            };
        })(globalThis.__cr_utf8_encode, globalThis.__cr_utf8_decode);
        delete globalThis.__cr_utf8_encode;
        delete globalThis.__cr_utf8_decode;
        "#,
    )?;

    Ok(())
}

fn build_ctx_object<'js>(
    ctx: &Ctx<'js>,
    plugin_id: &str,
    _shared: &Weak<KernelShared>,
) -> rquickjs::Result<Object<'js>> {
    let root = Object::new(ctx.clone())?;
    root.set("pluginId", plugin_id)?;

    // ctx.provide(serviceName, api)
    {
        let pid = plugin_id.to_string();
        root.set(
            "provide",
            Function::new(ctx.clone(), move |c: Ctx<'js>, service_name: String, api: Value<'js>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                let mut methods = Vec::new();
                let mut data_map = serde_json::Map::new();
                let service_obj = api.clone().into_object();

                if let Some(ref obj) = service_obj {
                    for prop in obj.props::<String, Value<'js>>() {
                        let (k, v) = prop?;
                        if v.is_function() {
                            methods.push(k);
                        } else if let Ok(jv) = js_to_json(&c, v) {
                            data_map.insert(k, jv);
                        }
                    }
                }

                let data = if data_map.is_empty() && !api.is_object() {
                    js_to_json(&c, api).unwrap_or(serde_json::Value::Null)
                } else {
                    serde_json::Value::Object(data_map)
                };

                {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let declared = inner
                        .registry
                        .manifest(&pid)
                        .is_some_and(|m| m.provides.iter().any(|p| p == &service_name));
                    if !declared {
                        return Err(set_host_err_and_throw(
                            &c,
                            PluginError::PermissionDenied {
                                plugin_id: pid.clone(),
                                permission: format!("provide undeclared service '{service_name}'"),
                            },
                        ));
                    }
                    inner
                        .registry
                        .provide(&pid, &service_name, data, methods)
                        .map_err(|e| set_host_err_and_throw(&c, e))?;
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::Service {
                            service_name: service_name.clone(),
                        });
                    }
                }

                // Store JS object only after registry validation succeeds so rejected calls never leak.
                if let Some(obj) = service_obj {
                    let ud = c.userdata::<SandboxUserData>().expect("userdata");
                    ud.tables
                        .borrow_mut()
                        .services
                        .insert(service_name.clone(), obj);
                }

                let pid2 = pid.clone();
                let svc2 = service_name;
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = inner.registry.remove_service_for_plugin(&pid2, &svc2);
                        if let Some(lc) = inner.lifecycles.get_mut(&pid2) {
                            lc.effects.remove_service(&svc2);
                        }
                    }
                    if let Some(ud) = c2.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().services.remove(&svc2);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    // ctx.has(serviceName) — gated to caller's declared `manifest.inject` or own `manifest.provides`
    let caller_id_has = plugin_id.to_string();
    root.set(
        "has",
        Function::new(ctx.clone(), move |c: Ctx<'js>, query: String| {
            clear_last_host_error(&c);
            let shared = upgrade_shared(&c)?;
            let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
            let req_spec = match InjectSpec::parse(&query) {
                Ok(s) => s,
                Err(_) => return Ok::<bool, rquickjs::Error>(false),
            };
            let allowed = inner.registry.manifest(&caller_id_has).is_some_and(|m| {
                m.inject.iter().any(|raw| {
                    InjectSpec::parse(raw)
                        .map(|s| s.name == req_spec.name && (req_spec.major.is_none() || s.major == req_spec.major))
                        .unwrap_or(false)
                }) || m.provides.iter().any(|raw| {
                    crate::manifest::ServiceToken::parse(raw)
                        .map(|s| s.name == req_spec.name)
                        .unwrap_or(false)
                })
            });
            if !allowed {
                return Ok::<bool, rquickjs::Error>(false);
            }
            Ok::<bool, rquickjs::Error>(inner.registry.has(&query))
        })?,
    )?;

    // ctx.inject(serviceName) — strictly gated to caller's declared `manifest.inject`
    let caller_id_inject = plugin_id.to_string();
    root.set(
        "inject",
        Function::new(ctx.clone(), move |c: Ctx<'js>, query: String| {
            clear_last_host_error(&c);
            let shared = upgrade_shared(&c)?;
            let svc_opt = {
                let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                let req_spec = InjectSpec::parse(&query)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let declared = inner
                    .registry
                    .manifest(&caller_id_inject)
                    .is_some_and(|m| {
                        m.inject.iter().any(|raw| {
                            InjectSpec::parse(raw)
                                .map(|s| s.name == req_spec.name && (req_spec.major.is_none() || s.major == req_spec.major))
                                .unwrap_or(false)
                        })
                    });
                if !declared {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: caller_id_inject.clone(),
                            permission: format!("undeclared inject '{query}' (add to manifest.inject)"),
                        },
                    ));
                }
                inner
                    .registry
                    .inject(&query)
                    .map_err(|e| set_host_err_and_throw(&c, e))?
                    .cloned()
            };
            let Some(svc) = svc_opt else {
                return Ok::<Value<'js>, rquickjs::Error>(Value::new_null(c.clone()));
            };

            let proxy = Object::new(c.clone())?;
            if let serde_json::Value::Object(map) = &svc.data {
                for (k, v) in map {
                    let jv = json_to_js(&c, v)?;
                    proxy.set(k.as_str(), jv)?;
                }
            }
            for method in svc.methods {
                let prov_id = svc.plugin_id.clone();
                let svc_name = svc.service_name.clone();
                let m_name = method.clone();
                let rpc_fn = Function::new(c.clone(), move |c2: Ctx<'js>, args: Rest<Value<'js>>| {
                    let sh = upgrade_shared(&c2)?;
                    let mut json_args = Vec::with_capacity(args.0.len());
                    for a in args.0 {
                        json_args.push(js_to_json(&c2, a)?);
                    }
                    let res = sh.call_service_method_shared(
                        &prov_id,
                        &svc_name,
                        &m_name,
                        json_args,
                    )
                    .map_err(|e| set_host_err_and_throw(&c2, e))?;
                    json_to_js(&c2, &res)
                })?;
                proxy.set(method.as_str(), rpc_fn)?;
            }

            Ok(proxy.into_value())
        })?,
    )?;

    // ctx.effect(fn)
    {
        let pid = plugin_id.to_string();
        root.set(
            "effect",
            Function::new(ctx.clone(), move |c: Ctx<'js>, setup: Function<'js>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                let ret: Value = setup.call(())?;
                let effect_id = if let Some(disp_fn) = ret.into_function() {
                    let id = store_disposer(&c, disp_fn);
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::JsEffect { effect_id: id });
                    }
                    Some(id)
                } else {
                    None
                };
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Some(eid) = effect_id {
                        let disp = c2
                            .userdata::<SandboxUserData>()
                            .and_then(|ud| ud.tables.borrow_mut().disposers.remove(&eid));
                        if let Some(f) = disp {
                            f.call::<_, ()>(())?;
                        }
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    // ctx.on(event, handler)
    {
        let pid = plugin_id.to_string();
        root.set(
            "on",
            Function::new(ctx.clone(), move |c: Ctx<'js>, event: String, handler: Function<'js>| {
                let shared = upgrade_shared(&c)?;
                let cb_ref = store_callback(&c, handler);
                let hook_id = {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let hid = inner.hooks.register_action(&pid, &event, cb_ref);
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::Hook { hook_id: hid });
                    }
                    hid
                };
                let pid2 = pid.clone();
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.hooks.remove_hook(hook_id);
                        if let Some(lc) = inner.lifecycles.get_mut(&pid2) {
                            lc.effects.remove_hook(hook_id);
                        }
                    }
                    if let Some(ud) = c2.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    // ctx.emit(event, payload) — enforces single-source-of-truth canonical event policy (`hooks.rs`)
    {
        let pid = plugin_id.to_string();
        root.set(
            "emit",
            Function::new(ctx.clone(), move |c: Ctx<'js>, event: String, args: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                let emit_check = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    match inner.registry.manifest(&pid) {
                        Some(manifest) => hooks::check_plugin_emit_allowed(&event, manifest),
                        None => Err(format!("plugin manifest not found for emit '{event}'")),
                    }
                };
                if let Err(reason) = emit_check {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: reason,
                        },
                    ));
                }
                let Some(_depth) = DispatchDepthGuard::try_enter() else {
                    shared.push_log(
                        &pid,
                        "warn",
                        format!("emit '{event}' dropped: max recursion depth {MAX_DISPATCH_DEPTH}"),
                    );
                    return Ok::<(), rquickjs::Error>(());
                };
                let payload = match args.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::Value::Null,
                };
                let handlers: Vec<HookEntry> = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.hooks.actions_for(&event)
                };
                for h in handlers {
                    if !shared.is_healthy_active(&h.plugin_id) {
                        continue;
                    }
                    if let Err(err) =
                        shared.invoke_callback_shared(&h.plugin_id, h.callback_ref, payload.clone())
                    {
                        shared.push_log(&h.plugin_id, "error", format!("action '{event}' error: {err}"));
                        shared.handle_plugin_fault(&h.plugin_id, &err);
                    }
                }
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }

    // ctx.filter(hook, fn_or_val, opts?)
    {
        let pid = plugin_id.to_string();
        root.set(
            "filter",
            Function::new(ctx.clone(), move |c: Ctx<'js>, hook: String, second: Value<'js>, rest: Rest<Value<'js>>| {
                let shared = upgrade_shared(&c)?;
                if let Some(handler) = second.clone().into_function() {
                    let priority = rest
                        .0
                        .into_iter()
                        .next()
                        .and_then(|v| v.into_object())
                        .and_then(|o| o.get::<_, Option<i32>>("priority").ok().flatten())
                        .unwrap_or(10);
                    let cb_ref = store_callback(&c, handler);
                    let hook_id = {
                        let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                        let hid = inner.hooks.register_filter(&pid, &hook, priority, cb_ref);
                        if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                            lc.effects.push(DisposerAction::Hook { hook_id: hid });
                        }
                        hid
                    };
                    let pid2 = pid.clone();
                    let disp = Function::new(c.clone(), move |c2: Ctx<'js>| {
                        if let Ok(sh) = upgrade_shared(&c2) {
                            let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                            inner.hooks.remove_hook(hook_id);
                            if let Some(lc) = inner.lifecycles.get_mut(&pid2) {
                                lc.effects.remove_hook(hook_id);
                            }
                        }
                        if let Some(ud) = c2.userdata::<SandboxUserData>() {
                            ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                        }
                        Ok::<(), rquickjs::Error>(())
                    })?;
                    Ok(disp.into_value())
                } else {
                    let initial = js_to_json(&c, second)?;
                    let out = run_filter_waterfall(&shared, &hook, initial);
                    json_to_js(&c, &out)
                }
            })?,
        )?;
    }

    // ctx.applyFilter(hook, initialValue)
    root.set(
        "applyFilter",
        Function::new(ctx.clone(), |c: Ctx<'js>, hook: String, initial: Value<'js>| {
            let shared = upgrade_shared(&c)?;
            let init_json = js_to_json(&c, initial)?;
            let out = run_filter_waterfall(&shared, &hook, init_json);
            json_to_js(&c, &out)
        })?,
    )?;

    // ctx.intercept(guard, handler)
    {
        let pid = plugin_id.to_string();
        root.set(
            "intercept",
            Function::new(ctx.clone(), move |c: Ctx<'js>, guard: String, handler: Function<'js>| {
                let shared = upgrade_shared(&c)?;
                let cb_ref = store_callback(&c, handler);
                let hook_id = {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let hid = inner.hooks.register_intercept(&pid, &guard, cb_ref);
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::Hook { hook_id: hid });
                    }
                    hid
                };
                let pid2 = pid.clone();
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        inner.hooks.remove_hook(hook_id);
                        if let Some(lc) = inner.lifecycles.get_mut(&pid2) {
                            lc.effects.remove_hook(hook_id);
                        }
                    }
                    if let Some(ud) = c2.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    // ctx.checkIntercept(guard, payload?) -> { allowed: boolean, reason?: string }
    // Evaluates registered HookKind::Intercept guards with recursion depth limit, DeadlineGuard
    // propagation, and fault isolation. Gated by the same canonical ownership policy as ctx.emit.
    {
        let pid = plugin_id.to_string();
        root.set(
            "checkIntercept",
            Function::new(ctx.clone(), move |c: Ctx<'js>, guard: String, args: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                let guard_check = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    match inner.registry.manifest(&pid) {
                        Some(manifest) => hooks::check_plugin_emit_allowed(&guard, manifest),
                        None => Err(format!("plugin manifest not found for checkIntercept '{guard}'")),
                    }
                };
                if let Err(reason) = guard_check {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: reason,
                        },
                    ));
                }
                let Some(_depth) = DispatchDepthGuard::try_enter() else {
                    shared.push_log(
                        &pid,
                        "warn",
                        format!("checkIntercept '{guard}' skipped: max recursion depth {MAX_DISPATCH_DEPTH}"),
                    );
                    return json_to_js(&c, &serde_json::json!({ "allowed": true }));
                };
                let payload = match args.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::Value::Null,
                };
                let handlers: Vec<HookEntry> = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.hooks.intercepts_for(&guard)
                };
                for h in handlers {
                    if !shared.is_healthy_active(&h.plugin_id) {
                        continue;
                    }
                    match shared.invoke_callback_shared(&h.plugin_id, h.callback_ref, payload.clone()) {
                        Ok(val) => {
                            if val.get("action").and_then(|v| v.as_str()) == Some("cancel") {
                                let reason = val
                                    .get("reason")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("cancelled by plugin")
                                    .to_string();
                                return json_to_js(
                                    &c,
                                    &serde_json::json!({ "allowed": false, "reason": reason }),
                                );
                            }
                        }
                        Err(err) => {
                            shared.push_log(
                                &h.plugin_id,
                                "error",
                                format!("intercept '{guard}' error: {err}"),
                            );
                            shared.handle_plugin_fault(&h.plugin_id, &err);
                        }
                    }
                }
                json_to_js(&c, &serde_json::json!({ "allowed": true }))
            })?,
        )?;
    }

    // ctx.command(commandId, handler)
    {
        let pid = plugin_id.to_string();
        root.set(
            "command",
            Function::new(ctx.clone(), move |c: Ctx<'js>, cmd_id: String, handler: Function<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::HotkeyRegister)?;
                {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some((existing_owner, _)) = inner.command_owners.get(&cmd_id) {
                        if existing_owner != &pid {
                            return Err(set_host_err_and_throw(
                                &c,
                                PluginError::PermissionDenied {
                                    plugin_id: pid.clone(),
                                    permission: format!("command '{cmd_id}' already owned by '{existing_owner}'"),
                                },
                            ));
                        }
                    }
                }
                shared
                    .host
                    .register_command(&pid, &cmd_id)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let cb_ref = store_callback(&c, handler);
                {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.command_owners.insert(cmd_id.clone(), (pid.clone(), cb_ref));
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        if !lc.commands.iter().any(|x| x == &cmd_id) {
                            lc.commands.push(cmd_id.clone());
                        }
                        if !lc.effects.has_command(&cmd_id) {
                            lc.effects.push(DisposerAction::Command {
                                command_id: cmd_id.clone(),
                            });
                        }
                    }
                }
                let pid2 = pid.clone();
                let cid2 = cmd_id;
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        // Compare BOTH owner AND cb_ref so disposing a stale handle never removes a newer registration
                        if inner
                            .command_owners
                            .get(&cid2)
                            .is_some_and(|(o, r)| o == &pid2 && *r == cb_ref)
                        {
                            inner.command_owners.remove(&cid2);
                            drop(inner);
                            let _ = sh.host.unregister_command(&pid2, &cid2);
                        }
                    }
                    if let Some(ud) = c2.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    // ctx.notice(text)
    {
        let pid = plugin_id.to_string();
        root.set(
            "notice",
            Function::new(ctx.clone(), move |c: Ctx<'js>, text: String| {
                let shared = upgrade_shared(&c)?;
                shared.host.show_notice(&pid, &text);
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }

    // ctx.i18n ({ lang(), dir(), t(key, fallback?) })
    {
        let i18n_obj = Object::new(ctx.clone())?;
        i18n_obj.set(
            "lang",
            Function::new(ctx.clone(), |c: Ctx<'js>| {
                let shared = upgrade_shared(&c)?;
                let lang = shared.inner.lock().unwrap_or_else(|e| e.into_inner()).active_lang.clone();
                Ok::<String, rquickjs::Error>(lang)
            })?,
        )?;
        i18n_obj.set(
            "dir",
            Function::new(ctx.clone(), |c: Ctx<'js>| {
                let shared = upgrade_shared(&c)?;
                let dir = shared.inner.lock().unwrap_or_else(|e| e.into_inner()).active_dir.clone();
                Ok::<String, rquickjs::Error>(dir)
            })?,
        )?;
        let pid = plugin_id.to_string();
        i18n_obj.set(
            "t",
            Function::new(ctx.clone(), move |c: Ctx<'js>, key: String, fallback: Rest<String>| {
                let shared = upgrade_shared(&c)?;
                let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                let lang = inner.active_lang.to_ascii_lowercase();
                let own_hit = inner
                    .sources
                    .get(&pid)
                    .and_then(|pkg| pkg.locales.get(&lang))
                    .and_then(|b| b.get("strings"))
                    .and_then(|s| s.get(&key))
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                if let Some(hit) = own_hit {
                    return Ok::<String, rquickjs::Error>(hit);
                }
                let mut other_ids: Vec<&String> = inner.sources.keys().filter(|k| *k != &pid).collect();
                other_ids.sort();
                for other_id in other_ids {
                    if let Some(pkg) = inner.sources.get(other_id) {
                        if let Some(hit) = pkg
                            .locales
                            .get(&lang)
                            .and_then(|b| b.get("plugins"))
                            .and_then(|pm| pm.get(&pid))
                            .and_then(|entry| entry.get("strings"))
                            .and_then(|s| s.get(&key))
                            .and_then(|v| v.as_str())
                        {
                            return Ok::<String, rquickjs::Error>(hit.to_string());
                        }
                    }
                }
                Ok::<String, rquickjs::Error>(fallback.0.into_iter().next().unwrap_or(key))
            })?,
        )?;
        root.set("i18n", i18n_obj)?;
    }

    // Timers: setTimeout, setInterval, clearTimeout, clearInterval
    {
        let pid = plugin_id.to_string();
        root.set(
            "setTimeout",
            Function::new(ctx.clone(), move |c: Ctx<'js>, func: Function<'js>, ms: u64| {
                let shared = upgrade_shared(&c)?;
                let cb_ref = store_callback(&c, func);
                let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                let now = inner.now_ms;
                let tid = inner.timers.schedule(&pid, cb_ref, ms, false, now);
                if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                    lc.effects.push(DisposerAction::Timer { timer_id: tid });
                }
                Ok::<u64, rquickjs::Error>(tid)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        root.set(
            "setInterval",
            Function::new(ctx.clone(), move |c: Ctx<'js>, func: Function<'js>, ms: u64| {
                let shared = upgrade_shared(&c)?;
                let cb_ref = store_callback(&c, func);
                let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                let now = inner.now_ms;
                let tid = inner.timers.schedule(&pid, cb_ref, ms, true, now);
                if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                    lc.effects.push(DisposerAction::Timer { timer_id: tid });
                }
                Ok::<u64, rquickjs::Error>(tid)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        root.set(
            "clearTimeout",
            Function::new(ctx.clone(), move |c: Ctx<'js>, tid: u64| {
                let shared = upgrade_shared(&c)?;
                let cb = {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let cb = inner.timers.cancel(&pid, tid);
                    if cb.is_some() {
                        if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                            lc.effects.remove_timer(tid);
                        }
                    }
                    cb
                };
                if let Some(cb_ref) = cb {
                    if let Some(ud) = c.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                }
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        root.set(
            "clearInterval",
            Function::new(ctx.clone(), move |c: Ctx<'js>, tid: u64| {
                let shared = upgrade_shared(&c)?;
                let cb = {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    let cb = inner.timers.cancel(&pid, tid);
                    if cb.is_some() {
                        if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                            lc.effects.remove_timer(tid);
                        }
                    }
                    cb
                };
                if let Some(cb_ref) = cb {
                    if let Some(ud) = c.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                }
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }

    // Namespaces: replay, chart, kernel, ui, storage, fs, crypto, tz,
    //             windows, hotkeys, workspace, db, trace, net, workers, migrations
    root.set("replay", build_replay_api(ctx, plugin_id)?)?;
    root.set("chart", build_chart_api(ctx, plugin_id)?)?;
    root.set("kernel", build_kernel_api(ctx, plugin_id)?)?;
    root.set("ui", build_ui_api(ctx, plugin_id)?)?;
    root.set("storage", build_storage_api(ctx, plugin_id)?)?;
    root.set("fs", build_fs_api(ctx, plugin_id)?)?;
    root.set("crypto", build_crypto_api(ctx)?)?;
    root.set("tz", build_tz_api(ctx, plugin_id)?)?;
    root.set("windows", build_windows_api(ctx, plugin_id)?)?;
    root.set("hotkeys", build_hotkeys_api(ctx, plugin_id)?)?;
    root.set("workspace", build_workspace_api(ctx, plugin_id)?)?;
    root.set("db", build_db_api(ctx, plugin_id)?)?;
    root.set("trace", build_trace_api(ctx, plugin_id)?)?;
    root.set("net", build_net_api(ctx, plugin_id)?)?;
    root.set("workers", build_workers_api(ctx)?)?;
    root.set("migrations", build_migrations_api(ctx, plugin_id)?)?;

    Ok(root)
}

fn build_replay_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "state",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DataRead)?;
                let val = shared
                    .host
                    .replay_state()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &val)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "getCursor",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DataRead)?;
                let val = shared
                    .host
                    .replay_get_cursor()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                match val {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "play",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                shared
                    .host
                    .replay_play()
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "pause",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                shared
                    .host
                    .replay_pause()
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "setSpeed",
            Function::new(ctx.clone(), move |c: Ctx<'js>, speed: f64| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                shared
                    .host
                    .replay_set_speed(speed)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "step",
            Function::new(ctx.clone(), move |c: Ctx<'js>, ticks: u32| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                shared
                    .host
                    .replay_step_ticks(ticks)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "stepBars",
            Function::new(ctx.clone(), move |c: Ctx<'js>, bars: u32, tf_seconds: u32| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                shared
                    .host
                    .replay_step_bars(bars, tf_seconds)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "seekUtc",
            Function::new(ctx.clone(), move |c: Ctx<'js>, utc_sec: i64, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                let opts = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!({}),
                };

                let Some(_depth) = DispatchDepthGuard::try_enter() else {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::HostError(format!(
                            "seekUtc dropped: max recursion depth {MAX_DISPATCH_DEPTH}"
                        )),
                    ));
                };
                // Run `beforeSeek` interceptors (isolate throwing interceptors instead of blaming caller)
                let interceptors: Vec<HookEntry> = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.hooks.intercepts_for(canonical::BEFORE_SEEK)
                };
                let from_utc = shared
                    .host
                    .replay_state()
                    .ok()
                    .and_then(|s| s.get("utc_sec").and_then(|v| v.as_i64()))
                    .unwrap_or(0);
                let ctx_payload = serde_json::json!({
                    "from_utc_sec": from_utc,
                    "target_utc_sec": utc_sec,
                    "opts": opts,
                });
                for h in interceptors {
                    match shared.invoke_callback_shared(&h.plugin_id, h.callback_ref, ctx_payload.clone()) {
                        Ok(res) => {
                            if res.get("action").and_then(|v| v.as_str()) == Some("cancel") {
                                let reason = res
                                    .get("reason")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("seek vetoed by plugin");
                                return Err(set_host_err_and_throw(
                                    &c,
                                    PluginError::HostError(format!("SEEK_VETOED: {reason}")),
                                ));
                            }
                        }
                        Err(e) => {
                            shared.push_log(&h.plugin_id, "error", format!("beforeSeek interceptor error: {e}"));
                        }
                    }
                }

                shared
                    .host
                    .replay_seek_utc(utc_sec, opts)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let landed_utc = shared
                    .host
                    .replay_state()
                    .ok()
                    .and_then(|s| s.get("utc_sec").and_then(|v| v.as_i64()))
                    .unwrap_or(utc_sec);
                let mut after_payload = ctx_payload;
                if let Some(m) = after_payload.as_object_mut() {
                    m.insert("landed_utc_sec".to_string(), serde_json::json!(landed_utc));
                }
                // Notify post-seek listeners only after seek succeeds (log errors cleanly)
                let after_actions: Vec<HookEntry> = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.hooks.actions_for(canonical::AFTER_SEEK)
                };
                for h in after_actions {
                    if let Err(e) = shared.invoke_callback_shared(
                        &h.plugin_id,
                        h.callback_ref,
                        after_payload.clone(),
                    ) {
                        shared.push_log(&h.plugin_id, "error", format!("after.seek listener error: {e}"));
                    }
                }
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "restoreCursor",
            Function::new(ctx.clone(), move |c: Ctx<'js>, cursor: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ReplayControl)?;
                let cur_json = js_to_json(&c, cursor)?;
                shared
                    .host
                    .replay_restore_cursor(cur_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }

    Ok(obj)
}

fn build_chart_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "setObject",
            Function::new(ctx.clone(), move |c: Ctx<'js>, ns: String, spec: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartDraw)?;
                if ns != pid {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: format!("chart:draw namespace '{ns}' (must be '{pid}')"),
                        },
                    ));
                }
                let spec_json = js_to_json(&c, spec)?;
                shared
                    .host
                    .chart_set_object(&ns, spec_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "deleteObject",
            Function::new(ctx.clone(), move |c: Ctx<'js>, ns: String, id: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartDraw)?;
                if ns != pid {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: format!("chart:draw namespace '{ns}'"),
                        },
                    ));
                }
                shared
                    .host
                    .chart_delete_object(&ns, &id)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "clearNamespace",
            Function::new(ctx.clone(), move |c: Ctx<'js>, ns: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartDraw)?;
                if ns != pid {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: format!("chart:draw namespace '{ns}'"),
                        },
                    ));
                }
                shared
                    .host
                    .chart_clear_namespace(&ns)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "setScene",
            Function::new(ctx.clone(), move |c: Ctx<'js>, scene_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                if shared.check_permission(&pid, Permission::SceneRender).is_err() {
                    if let Err(err) = shared.check_permission(&pid, Permission::ChartDraw) {
                        return Err(set_host_err_and_throw(&c, err));
                    }
                }
                let scene_json = js_to_json(&c, scene_val)?;
                if let Some(arr) = scene_json.get("primitives").and_then(|v| v.as_array()) {
                    if arr.len() > 256 {
                        return Err(set_host_err_and_throw(
                            &c,
                            PluginError::HostError("scene exceeds 256 primitive quota".into()),
                        ));
                    }
                }
                shared
                    .host
                    .chart_set_scene(&pid, scene_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "viewport",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartTelemetry)?;
                match shared.host.chart_viewport().map_err(|e| set_host_err_and_throw(&c, e))? {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "symbolSpec",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::SymbolSpec)?;
                match shared.host.symbol_spec().map_err(|e| set_host_err_and_throw(&c, e))? {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "accountInfo",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::AccountRead)?;
                match shared.host.account_info().map_err(|e| set_host_err_and_throw(&c, e))? {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "exportDrawings",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartDrawings)?;
                let data = shared
                    .host
                    .chart_export_drawings()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &data)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "importDrawings",
            Function::new(ctx.clone(), move |c: Ctx<'js>, drawings: Value<'js>, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartDrawings)?;
                let replace_all = rest
                    .0
                    .into_iter()
                    .next()
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let data = js_to_json(&c, drawings)?;
                shared
                    .host
                    .chart_import_drawings(data, replace_all)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "saveTemplate",
            Function::new(ctx.clone(), move |c: Ctx<'js>, chart_tf: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartTemplate)?;
                let bytes = shared
                    .host
                    .chart_save_template(&chart_tf)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                TypedArray::<u8>::new(c, bytes)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "applyTemplate",
            Function::new(ctx.clone(), move |c: Ctx<'js>, chart_tf: String, bytes_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartTemplate)?;
                let bytes = extract_bytes(&c, bytes_val)?;
                shared
                    .host
                    .chart_apply_template(&chart_tf, &bytes)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "screenshot",
            Function::new(ctx.clone(), move |c: Ctx<'js>, chart_tf: String, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartSnap)?;
                let opts = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!({}),
                };
                shared
                    .host
                    .chart_screenshot(&chart_tf, opts)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }

    Ok(obj)
}

fn build_kernel_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "registerDataProvider",
            Function::new(ctx.clone(), move |c: Ctx<'js>, plan: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::KernelDataProvider)?;
                let plan_json = js_to_json(&c, plan)?;
                let handle = shared
                    .host
                    .kernel_register_data_provider(&pid, plan_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;

                let sh_weak = Arc::downgrade(&shared);
                let pid2 = pid.clone();
                {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::Custom(Box::new(move || {
                            if let Some(s) = sh_weak.upgrade() {
                                let _ = s.host.kernel_unregister_data_provider(&pid2, handle);
                            }
                        })));
                    }
                }

                let pid3 = pid.clone();
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let _ = sh.host.kernel_unregister_data_provider(&pid3, handle);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    {
        let pid = plugin_id.to_string();
        obj.set(
            "registerTimeProjector",
            Function::new(ctx.clone(), move |c: Ctx<'js>, proj: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::KernelTimeProjector)?;
                let proj_json = js_to_json(&c, proj)?;
                let handle = shared
                    .host
                    .kernel_register_time_projector(&pid, proj_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;

                let sh_weak = Arc::downgrade(&shared);
                let pid2 = pid.clone();
                {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                        lc.effects.push(DisposerAction::Custom(Box::new(move || {
                            if let Some(s) = sh_weak.upgrade() {
                                let _ = s.host.kernel_unregister_time_projector(&pid2, handle);
                            }
                        })));
                    }
                }

                let pid3 = pid.clone();
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let _ = sh.host.kernel_unregister_time_projector(&pid3, handle);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    Ok(obj)
}

fn build_ui_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "render",
            Function::new(ctx.clone(), move |c: Ctx<'js>, widget_id: String, spec: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::UiSlots)?;
                let spec_json = js_to_json(&c, spec)?;
                shared
                    .host
                    .ui_render(&pid, &widget_id, spec_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(lc) = inner.lifecycles.get_mut(&pid) {
                    if !lc.ui_widgets.contains(&widget_id) {
                        lc.ui_widgets.push(widget_id.clone());
                        lc.effects.push(DisposerAction::UiWidget { widget_id });
                    }
                }
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "post",
            Function::new(ctx.clone(), move |c: Ctx<'js>, widget_id: String, msg: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::UiSlots)?;
                let msg_json = js_to_json(&c, msg)?;
                shared
                    .host
                    .ui_post(&pid, &widget_id, msg_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "onMessage",
            Function::new(ctx.clone(), move |c: Ctx<'js>, widget_id: String, handler: Function<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::UiSlots)?;
                let cb_ref = store_callback(&c, handler);
                {
                    let mut inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner
                        .ui_message_handlers
                        .entry((pid.clone(), widget_id.clone()))
                        .or_default()
                        .push(cb_ref);
                }
                let pid2 = pid.clone();
                let wid2 = widget_id;
                Function::new(c.clone(), move |c2: Ctx<'js>| {
                    if let Ok(sh) = upgrade_shared(&c2) {
                        let mut inner = sh.inner.lock().unwrap_or_else(|e| e.into_inner());
                        if let Some(list) = inner.ui_message_handlers.get_mut(&(pid2.clone(), wid2.clone())) {
                            list.retain(|&id| id != cb_ref);
                        }
                    }
                    if let Some(ud) = c2.userdata::<SandboxUserData>() {
                        ud.tables.borrow_mut().callbacks.remove(&cb_ref);
                    }
                    Ok::<(), rquickjs::Error>(())
                })
            })?,
        )?;
    }

    Ok(obj)
}

fn build_storage_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "get",
            Function::new(ctx.clone(), move |c: Ctx<'js>, key: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let val = shared
                    .host
                    .storage_get(&pid, &key)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                match val {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "set",
            Function::new(ctx.clone(), move |c: Ctx<'js>, key: String, val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let jv = js_to_json(&c, val)?;
                shared
                    .host
                    .storage_set(&pid, &key, jv)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "getBytes",
            Function::new(ctx.clone(), move |c: Ctx<'js>, key: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let opt = shared
                    .host
                    .storage_get_bytes(&pid, &key)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                match opt {
                    Some(bytes) => Ok::<Value<'js>, rquickjs::Error>(
                        TypedArray::<u8>::new(c.clone(), bytes)?.into_value(),
                    ),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "setBytes",
            Function::new(ctx.clone(), move |c: Ctx<'js>, key: String, bytes_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let bytes = extract_bytes(&c, bytes_val)?;
                shared
                    .host
                    .storage_set_bytes(&pid, &key, &bytes)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }

    Ok(obj)
}

fn build_fs_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;

    {
        let pid = plugin_id.to_string();
        obj.set(
            "pickOpen",
            Function::new(ctx.clone(), move |c: Ctx<'js>, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let filters = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!([]),
                };
                let tok = shared
                    .host
                    .fs_pick_open(&pid, filters)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                tok.into_js(&c)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "pickSave",
            Function::new(ctx.clone(), move |c: Ctx<'js>, default_name: String, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let filters = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!([]),
                };
                let tok = shared
                    .host
                    .fs_pick_save(&pid, &default_name, filters)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                tok.into_js(&c)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "pickFolder",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let tok = shared
                    .host
                    .fs_pick_folder(&pid)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                tok.into_js(&c)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "listDir",
            Function::new(ctx.clone(), move |c: Ctx<'js>, dir_token: String, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let opts = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!({}),
                };
                let entries = shared
                    .host
                    .fs_list_dir(&pid, &dir_token, opts)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let jv = serde_json::to_value(entries).unwrap_or(serde_json::json!([]));
                json_to_js(&c, &jv)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "readPicked",
            Function::new(ctx.clone(), move |c: Ctx<'js>, file_token: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let bytes = shared
                    .host
                    .fs_read_picked(&pid, &file_token)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                TypedArray::<u8>::new(c, bytes)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "readSlice",
            Function::new(ctx.clone(), move |c: Ctx<'js>, file_token: String, offset: u64, len: usize| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                if len > MAX_READ_SLICE_BYTES {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::HostError(format!(
                            "readSlice len {len} exceeds max {MAX_READ_SLICE_BYTES} bytes"
                        )),
                    ));
                }
                let bytes = shared
                    .host
                    .fs_read_slice(&pid, &file_token, offset, len)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                TypedArray::<u8>::new(c, bytes)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "writeAtomic",
            Function::new(ctx.clone(), move |c: Ctx<'js>, file_token: String, bytes_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let bytes = extract_bytes(&c, bytes_val)?;
                shared
                    .host
                    .fs_write_atomic(&pid, &file_token, &bytes)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "writeAtomicInDir",
            Function::new(
                ctx.clone(),
                move |c: Ctx<'js>, dir_token: String, rel_path: String, bytes_val: Value<'js>| {
                    clear_last_host_error(&c);
                    let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                    let bytes = extract_bytes(&c, bytes_val)?;
                    shared
                        .host
                        .fs_write_atomic_in_dir(&pid, &dir_token, &rel_path, &bytes)
                        .map_err(|e| set_host_err_and_throw(&c, e))
                },
            )?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "readInDir",
            Function::new(ctx.clone(), move |c: Ctx<'js>, dir_token: String, rel_path: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let bytes = shared
                    .host
                    .fs_read_in_dir(&pid, &dir_token, &rel_path)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                TypedArray::<u8>::new(c, bytes)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "copyInDir",
            Function::new(
                ctx.clone(),
                move |c: Ctx<'js>, dir_token: String, src_rel: String, dst_rel: String| {
                    clear_last_host_error(&c);
                    let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                    shared
                        .host
                        .fs_copy_in_dir(&pid, &dir_token, &src_rel, &dst_rel)
                        .map_err(|e| set_host_err_and_throw(&c, e))
                },
            )?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "removeInDir",
            Function::new(ctx.clone(), move |c: Ctx<'js>, dir_token: String, rel_path: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                shared
                    .host
                    .fs_remove_in_dir(&pid, &dir_token, &rel_path)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "stat",
            Function::new(ctx.clone(), move |c: Ctx<'js>, token: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::FsAsk)?;
                let st = shared
                    .host
                    .fs_stat(&pid, &token)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let jv = serde_json::to_value(st).unwrap_or(serde_json::Value::Null);
                json_to_js(&c, &jv)
            })?,
        )?;
    }

    Ok(obj)
}

fn build_crypto_api<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    obj.set(
        "sha256",
        Function::new(ctx.clone(), |c: Ctx<'js>, input: Value<'js>| {
            let bytes = extract_bytes(&c, input)?;
            Ok::<String, rquickjs::Error>(sha256_hex(&bytes))
        })?,
    )?;
    Ok(obj)
}

fn build_tz_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    let pid = plugin_id.to_string();
    obj.set(
        "convert",
        Function::new(
            ctx.clone(),
            move |c: Ctx<'js>, utc_sec: i64, iana_zone: String, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = upgrade_shared(&c)?;
                let has_any_time_perm = {
                    let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                    inner.registry.manifest(&pid).is_some_and(|m| {
                        m.has_permission(Permission::TimeRead)
                            || m.has_permission(Permission::KernelTimeProjector)
                            || m.has_permission(Permission::DataRead)
                            || m.has_permission(Permission::ChartDrawings)
                    })
                };
                if !has_any_time_perm {
                    return Err(set_host_err_and_throw(
                        &c,
                        PluginError::PermissionDenied {
                            plugin_id: pid.clone(),
                            permission: Permission::TimeRead.as_str().to_string(),
                        },
                    ));
                }

                let extra = rest
                    .0
                    .into_iter()
                    .next()
                    .and_then(|v| v.as_number())
                    .filter(|n| n.is_finite())
                    .map(|n| n.round().clamp(-840.0, 840.0) as i32);
                let res = tz_convert(utc_sec, &iana_zone, extra)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let jv = serde_json::to_value(res)
                    .map_err(|e| set_host_err_and_throw(&c, PluginError::HostError(e.to_string())))?;
                json_to_js(&c, &jv)
            },
        )?,
    )?;
    Ok(obj)
}

fn build_windows_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "create",
            Function::new(ctx.clone(), move |c: Ctx<'js>, spec: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::WindowCreate)?;
                let spec_json = js_to_json(&c, spec)?;
                shared
                    .host
                    .window_create(&pid, spec_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "update",
            Function::new(ctx.clone(), move |c: Ctx<'js>, win_id: String, patch: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::WindowCreate)?;
                let patch_json = js_to_json(&c, patch)?;
                shared
                    .host
                    .window_update(&pid, &win_id, patch_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "post",
            Function::new(ctx.clone(), move |c: Ctx<'js>, win_id: String, msg: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::WindowCreate)?;
                let msg_json = js_to_json(&c, msg)?;
                shared
                    .host
                    .window_post(&pid, &win_id, msg_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "close",
            Function::new(ctx.clone(), move |c: Ctx<'js>, win_id: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::WindowCreate)?;
                shared
                    .host
                    .window_close(&pid, &win_id)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    Ok(obj)
}

fn build_hotkeys_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "register",
            Function::new(ctx.clone(), move |c: Ctx<'js>, spec: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::HotkeyRegister)?;
                let spec_json = js_to_json(&c, spec)?;
                shared
                    .host
                    .hotkey_register(&pid, spec_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "unregister",
            Function::new(ctx.clone(), move |c: Ctx<'js>, action_id: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::HotkeyRegister)?;
                shared
                    .host
                    .hotkey_unregister(&pid, &action_id)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "list",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::HotkeyRegister)?;
                let val = shared
                    .host
                    .hotkey_list()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &val)
            })?,
        )?;
    }
    Ok(obj)
}

fn build_workspace_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "info",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let val = shared
                    .host
                    .workspace_info()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &val)
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "writeSaveFile",
            Function::new(ctx.clone(), move |c: Ctx<'js>, rel_path: String, data_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let bytes = extract_bytes(&c, data_val)?;
                shared
                    .host
                    .workspace_write_save_file(&pid, &rel_path, &bytes)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "readSaveFile",
            Function::new(ctx.clone(), move |c: Ctx<'js>, rel_path: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let opt = shared
                    .host
                    .workspace_read_save_file(&pid, &rel_path)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                match opt {
                    Some(bytes) => Ok::<Value<'js>, rquickjs::Error>(
                        TypedArray::<u8>::new(c.clone(), bytes)?.into_value(),
                    ),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "saveSnapshotPng",
            Function::new(ctx.clone(), move |c: Ctx<'js>, name: String, data_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartSnap)?;
                let bytes = extract_bytes(&c, data_val)?;
                shared
                    .host
                    .workspace_save_snapshot_png(&pid, &name, &bytes)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "saveSnapshotMeta",
            Function::new(ctx.clone(), move |c: Ctx<'js>, snap_id: String, meta_val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartSnap)?;
                let meta_json = js_to_json(&c, meta_val)?;
                shared
                    .host
                    .workspace_save_snapshot_meta(&pid, &snap_id, meta_json)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "readSnapshotMeta",
            Function::new(ctx.clone(), move |c: Ctx<'js>, snap_id: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartSnap)?;
                match shared
                    .host
                    .workspace_read_snapshot_meta(&snap_id)
                    .map_err(|e| set_host_err_and_throw(&c, e))?
                {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "listSnapshots",
            Function::new(ctx.clone(), move |c: Ctx<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::ChartSnap)?;
                let list = shared
                    .host
                    .workspace_list_snapshots()
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                let val = serde_json::json!(list);
                json_to_js(&c, &val)
            })?,
        )?;
    }
    Ok(obj)
}

fn build_db_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "get",
            Function::new(ctx.clone(), move |c: Ctx<'js>, table: String, key: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DbOwn)?;
                let opt = shared
                    .host
                    .db_get(&pid, &table, &key)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                match opt {
                    Some(v) => json_to_js(&c, &v),
                    None => Ok(Value::new_null(c.clone())),
                }
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "set",
            Function::new(ctx.clone(), move |c: Ctx<'js>, table: String, key: String, val: Value<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DbOwn)?;
                let jv = js_to_json(&c, val)?;
                shared
                    .host
                    .db_set(&pid, &table, &key, jv)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "delete",
            Function::new(ctx.clone(), move |c: Ctx<'js>, table: String, key: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DbOwn)?;
                shared
                    .host
                    .db_delete(&pid, &table, &key)
                    .map_err(|e| set_host_err_and_throw(&c, e))
            })?,
        )?;
    }
    {
        let pid = plugin_id.to_string();
        obj.set(
            "queryPrefix",
            Function::new(ctx.clone(), move |c: Ctx<'js>, table: String, prefix: String| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::DbOwn)?;
                let rows = shared
                    .host
                    .db_query_prefix(&pid, &table, &prefix)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &serde_json::Value::Array(rows))
            })?,
        )?;
    }
    Ok(obj)
}

fn build_trace_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "span",
            Function::new(ctx.clone(), move |c: Ctx<'js>, event: String, rest: Rest<Value<'js>>| {
                let shared = upgrade_shared(&c)?;
                let payload = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v).unwrap_or(serde_json::Value::Null),
                    None => serde_json::Value::Null,
                };
                shared.host.trace_span_record(
                    &pid,
                    serde_json::json!({
                        "event": event,
                        "payload": payload,
                    }),
                );
                Ok::<(), rquickjs::Error>(())
            })?,
        )?;
    }
    Ok(obj)
}

fn build_net_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "fetch",
            Function::new(ctx.clone(), move |c: Ctx<'js>, url: String, rest: Rest<Value<'js>>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::NetFetch)?;
                let opts = match rest.0.into_iter().next() {
                    Some(v) => js_to_json(&c, v)?,
                    None => serde_json::json!({}),
                };
                let res = shared
                    .host
                    .net_fetch(&pid, &url, opts)
                    .map_err(|e| set_host_err_and_throw(&c, e))?;
                json_to_js(&c, &res)
            })?,
        )?;
    }
    Ok(obj)
}

/// Builds `ctx.workers`.
///
/// NOTE: `runChunked` executes **synchronously via cooperative slicing on the calling
/// QuickJS thread**. It does NOT spawn a background thread or Web Worker, and remains
/// bounded by the plugin's `limits.maxExecMs` and `limits.maxMemoryMb`.
fn build_workers_api<'js>(ctx: &Ctx<'js>) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    ctx.eval::<(), _>(
        r#"
        globalThis.__mtd_run_chunked = function(items, chunkSize, fn) {
            const size = Math.max(1, Number(chunkSize) || 64);
            const out = [];
            for (let i = 0; i < items.length; i += size) {
                const slice = items.slice(i, i + size);
                out.push(fn(slice, i));
            }
            return out;
        };
        "#,
    )?;
    let helper: Function = ctx.globals().get("__mtd_run_chunked")?;
    let _ = ctx.globals().remove("__mtd_run_chunked");
    obj.set("runChunked", helper)?;
    Ok(obj)
}

fn build_migrations_api<'js>(ctx: &Ctx<'js>, plugin_id: &str) -> rquickjs::Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    {
        let pid = plugin_id.to_string();
        obj.set(
            "onUpgrade",
            Function::new(ctx.clone(), move |c: Ctx<'js>, target_ver: u32, handler: Function<'js>| {
                clear_last_host_error(&c);
                let shared = check_perm(&c, &pid, Permission::StorageOwn)?;
                let cur_ver = match shared.host.storage_get(&pid, "__schemaVersion") {
                    Ok(Some(v)) => v.as_u64().ok_or_else(|| {
                        set_host_err_and_throw(
                            &c,
                            PluginError::HostError(
                                "corrupted __schemaVersion in plugin storage (expected unsigned integer)".into(),
                            ),
                        )
                    })? as u32,
                    Ok(None) => 0,
                    Err(e) => return Err(set_host_err_and_throw(&c, e)),
                };
                if cur_ver < target_ver {
                    let _: Value = handler.call((cur_ver, target_ver))?;
                    shared
                        .host
                        .storage_set(
                            &pid,
                            "__schemaVersion",
                            serde_json::json!(target_ver),
                        )
                        .map_err(|e| set_host_err_and_throw(&c, e))?;
                }
                Ok::<u32, rquickjs::Error>(target_ver)
            })?,
        )?;
    }
    Ok(obj)
}

fn run_filter_waterfall(
    shared: &Arc<KernelShared>,
    hook: &str,
    initial: serde_json::Value,
) -> serde_json::Value {
    let Some(_depth) = DispatchDepthGuard::try_enter() else {
        return initial;
    };
    let handlers: Vec<HookEntry> = {
        let inner = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.hooks.filters_for(hook)
    };
    let mut current = initial;
    for h in handlers {
        match shared.invoke_callback_shared(
            &h.plugin_id,
            h.callback_ref,
            current.clone(),
        ) {
            Ok(next) => {
                if !next.is_null() {
                    current = next;
                }
            }
            Err(err) => {
                shared.push_log(&h.plugin_id, "error", format!("filter '{hook}' error: {err}"));
            }
        }
    }
    current
}

fn js_to_json<'js>(ctx: &Ctx<'js>, val: Value<'js>) -> rquickjs::Result<serde_json::Value> {
    if val.is_undefined() || val.is_null() {
        return Ok(serde_json::Value::Null);
    }
    let Some(s) = ctx.json_stringify(val)? else {
        return Ok(serde_json::Value::Null);
    };
    let rust_str = s.to_string()?;
    serde_json::from_str(&rust_str)
        .map_err(|e| Exception::throw_message(ctx, &format!("JSON parse error: {e}")))
}

fn json_to_js<'js>(ctx: &Ctx<'js>, val: &serde_json::Value) -> rquickjs::Result<Value<'js>> {
    let raw = serde_json::to_string(val)
        .map_err(|e| Exception::throw_message(ctx, &format!("JSON stringify error: {e}")))?;
    ctx.json_parse(raw)
}

fn extract_bytes<'js>(ctx: &Ctx<'js>, val: Value<'js>) -> rquickjs::Result<Vec<u8>> {
    if let Some(s) = val.as_string() {
        return Ok(s.to_string()?.into_bytes());
    }
    if let Some(obj) = val.clone().into_object() {
        if let Ok(ta) = TypedArray::<u8>::from_object(obj.clone()) {
            if let Some(bytes) = ta.as_bytes() {
                return Ok(bytes.to_vec());
            }
        }
        if let Some(ab) = ArrayBuffer::from_object(obj) {
            if let Some(bytes) = ab.as_bytes() {
                return Ok(bytes.to_vec());
            }
        }
    }
    Err(Exception::throw_type(
        ctx,
        "expected Uint8Array, ArrayBuffer, or string",
    ))
}

fn js_val_to_log_string<'js>(ctx: &Ctx<'js>, val: Value<'js>) -> String {
    if let Some(s) = val.as_string() {
        return s.to_string().unwrap_or_default();
    }
    if val.is_undefined() {
        return "undefined".to_string();
    }
    if val.is_null() {
        return "null".to_string();
    }
    if let Some(b) = val.as_bool() {
        return b.to_string();
    }
    if let Some(n) = val.as_number() {
        return n.to_string();
    }
    if let Ok(Some(s)) = ctx.json_stringify(val) {
        return s.to_string().unwrap_or_else(|_| "[object]".to_string());
    }
    "[value]".to_string()
}
