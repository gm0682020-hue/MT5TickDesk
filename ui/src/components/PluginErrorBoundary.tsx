import React from 'react';

interface State {
  hasError: boolean;
  message: string;
}

interface Props {
  label?: string;
  children: React.ReactNode;
}

/** Prevents a faulty plugin widget from crashing the entire Focus Bar or Studio window. */
export class PluginErrorBoundary extends React.Component<Props, State> {
  state: State = { hasError: false, message: '' };

  static getDerivedStateFromError(error: Error): State {
    return { hasError: true, message: error.message || 'Widget crashed' };
  }

  render() {
    if (this.state.hasError) {
      return (
        <div className="px-2 py-1 rounded border border-[var(--cr-border)] bg-[var(--cr-sl-bg)] text-[11px] text-[var(--cr-sl)] flex items-center gap-2">
          <span className="truncate">
            {this.props.label ? `${this.props.label}: ` : ''}
            {this.state.message}
          </span>
          <button
            type="button"
            onClick={() => this.setState({ hasError: false, message: '' })}
            className="underline shrink-0 cursor-pointer"
          >
            Retry
          </button>
        </div>
      );
    }
    return this.props.children;
  }
}
