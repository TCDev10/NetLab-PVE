interface Props {
  lines: string[];
  onClear?: () => void;
}

export function EquivalentCommandsLog({ lines, onClear }: Props) {
  return (
    <div className="equiv-commands">
      <div className="equiv-commands-header">
        <span>Equivalent OS Commands</span>
        {onClear && (
          <button type="button" className="btn" onClick={onClear}>
            Pulisci log
          </button>
        )}
      </div>
      <pre className="equiv-commands-body" aria-live="polite">
        {lines.length === 0
          ? "# I comandi reali appariranno qui dopo ogni Applica"
          : lines.map((l) => (l.startsWith(">") || l.startsWith("#") ? l : `> ${l}`)).join("\n")}
      </pre>
    </div>
  );
}
