import { DESKTOP_APPS, type DesktopAppId } from "./types";

interface Props {
  onOpen: (id: DesktopAppId) => void;
}

export function DesktopLauncher({ onOpen }: Props) {
  return (
    <div className="desktop-launcher">
      <p className="muted desktop-launcher-hint">
        Applicazioni guest collegate al container — clicca un&apos;icona per aprire.
      </p>
      <div className="desktop-icon-grid">
        {DESKTOP_APPS.map((app) => (
          <button
            key={app.id}
            type="button"
            className="desktop-icon"
            title={app.description}
            onClick={() => onOpen(app.id)}
          >
            <span className="desktop-icon-badge" aria-hidden>
              {app.icon}
            </span>
            <span className="desktop-icon-label">{app.label}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
