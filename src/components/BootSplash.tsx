interface Props {
  progress: number;
  label: string;
  error: string | null;
  onRetry: () => void;
}

export function BootSplash({ progress, label, error, onRetry }: Props) {
  const pct = Math.max(0, Math.min(100, Math.round(progress)));

  return (
    <div className="boot-splash-react" role="status" aria-live="polite">
      <div className="boot-splash-card">
        <h1>NetLab PVE</h1>
        {error ? (
          <>
            <p className="boot-splash-error">{error}</p>
            <button type="button" className="primary" onClick={onRetry}>
              Riprova
            </button>
          </>
        ) : (
          <>
            <div
              className="boot-progress-track"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={pct}
              role="progressbar"
            >
              <div
                className="boot-progress-fill"
                style={{ width: `${pct}%` }}
              />
            </div>
            <p className="muted">{label}</p>
            <p className="boot-splash-pct">{pct}%</p>
          </>
        )}
      </div>
    </div>
  );
}
