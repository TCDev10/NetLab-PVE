import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
  children: ReactNode;
}

interface State {
  error: Error | null;
}

export class AppErrorBoundary extends Component<Props, State> {
  override state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  override componentDidCatch(error: Error, info: ErrorInfo): void {
    console.error("NetLab UI crash:", error, info.componentStack);
  }

  private reload = (): void => {
    window.location.reload();
  };

  private clear = (): void => {
    this.setState({ error: null });
  };

  override render(): ReactNode {
    const { error } = this.state;
    if (!error) return this.props.children;

    const stack = (error.stack ?? error.message).slice(0, 800);

    return (
      <div className="boot-error-screen" role="alert">
        <h1>Errore interfaccia NetLab PVE</h1>
        <p>
          L&apos;applicazione ha interrotto il rendering. Puoi riprovare a
          ricaricare la finestra.
        </p>
        <pre className="boot-error-stack">{stack}</pre>
        <div className="modal-actions">
          <button type="button" onClick={this.clear}>
            Riprova senza ricaricare
          </button>
          <button type="button" className="primary" onClick={this.reload}>
            Ricarica
          </button>
        </div>
      </div>
    );
  }
}
