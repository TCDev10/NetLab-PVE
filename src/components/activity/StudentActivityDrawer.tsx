import { useEffect, useMemo, useState } from "react";

import { useActivityStore } from "../../store/useActivityStore";

function formatCountdown(totalSec: number): string {
  if (totalSec < 0) return "00:00";
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function StudentActivityDrawer() {
  const session = useActivityStore((s) => s.session);
  const open = useActivityStore((s) => s.studentDrawerOpen);
  const setOpen = useActivityStore((s) => s.setStudentDrawerOpen);
  const lastReport = useActivityStore((s) => s.lastReport);
  const evaluate = useActivityStore((s) => s.evaluate);
  const unlock = useActivityStore((s) => s.unlock);
  const busy = useActivityStore((s) => s.busy);
  const error = useActivityStore((s) => s.error);
  const [unlockPwd, setUnlockPwd] = useState("");
  const [now, setNow] = useState(() => Date.now());

  const pkg = session?.package;
  const student = session?.mode === "student";

  useEffect(() => {
    if (!student || !pkg?.metadata.timerMinutes || !session?.startedAtUnixMs) {
      return;
    }
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [student, pkg?.metadata.timerMinutes, session?.startedAtUnixMs]);

  const remainingSec = useMemo(() => {
    const mins = pkg?.metadata.timerMinutes;
    const start = session?.startedAtUnixMs;
    if (!mins || !start) return null;
    const end = start + mins * 60_000;
    return Math.floor((end - now) / 1000);
  }, [pkg?.metadata.timerMinutes, session?.startedAtUnixMs, now]);

  if (!student || !pkg) return null;

  const report = lastReport ?? session?.lastReport ?? null;
  const percent = report?.percent ?? 0;

  return (
    <aside
      className={`student-activity-drawer${open ? " open" : " collapsed"}`}
      aria-label="Pannello attività studente"
    >
      <header className="student-activity-header">
        <strong>{pkg.metadata.title}</strong>
        <button
          type="button"
          className="ghost"
          onClick={() => setOpen(!open)}
          aria-expanded={open}
        >
          {open ? "−" : "+"}
        </button>
      </header>

      {open ? (
        <div className="student-activity-body">
          {remainingSec !== null ? (
            <div
              className={`activity-timer${remainingSec <= 0 ? " expired" : ""}`}
            >
              Tempo: {formatCountdown(remainingSec)}
            </div>
          ) : null}

          <div className="activity-instructions-view">
            {pkg.metadata.instructions || (
              <span className="muted">Nessuna traccia.</span>
            )}
          </div>

          <div className="activity-score-bar" aria-label="Punteggio">
            <div
              className="activity-score-fill"
              style={{ width: `${Math.min(100, Math.max(0, percent))}%` }}
            />
            <span className="activity-score-label">
              {report
                ? `${report.earnedPoints}/${report.totalPoints} pt (${percent.toFixed(0)}%)`
                : "— / — pt"}
            </span>
          </div>

          {error ? (
            <div className="banner" role="alert">
              {error}
            </div>
          ) : null}

          <button
            type="button"
            className="primary activity-check-btn"
            disabled={busy}
            onClick={() => void evaluate()}
          >
            Verifica Risultati
          </button>

          {report ? (
            <table className="activity-results-table">
              <thead>
                <tr>
                  <th>Obiettivo</th>
                  <th>Esito</th>
                  <th>Pt</th>
                </tr>
              </thead>
              <tbody>
                {report.results.map((r) => (
                  <tr key={r.ruleId} className={r.passed ? "pass" : "fail"}>
                    <td>
                      <div>{r.name}</div>
                      <small className="muted">{r.detail}</small>
                    </td>
                    <td>{r.passed ? "PASS" : "FAIL"}</td>
                    <td>{r.passed ? r.points : 0}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : null}

          {!session?.teacherUnlocked ? (
            <div className="activity-unlock">
              <label>
                Sblocca docente
                <input
                  type="password"
                  value={unlockPwd}
                  onChange={(e) => setUnlockPwd(e.target.value)}
                  placeholder="password"
                />
              </label>
              <button
                type="button"
                disabled={!unlockPwd}
                onClick={() => void unlock(unlockPwd)}
              >
                Sblocca
              </button>
            </div>
          ) : (
            <p className="muted">Modalità docente sbloccata — vincoli UI disattivi.</p>
          )}
        </div>
      ) : null}
    </aside>
  );
}
