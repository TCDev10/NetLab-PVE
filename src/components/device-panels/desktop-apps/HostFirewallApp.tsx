import { useCallback, useEffect, useState } from "react";

import { executeGuestAction, fetchGuestState } from "../../../api/tauriClient";
import { isLiveGuestState } from "../../../types/guest";
import type { DesktopAppProps } from "./types";

interface RuleForm {
  chain: "input" | "output";
  action: "accept" | "drop" | "reject";
  protocol: string;
  dport: string;
  comment: string;
}

export function HostFirewallApp({ node }: DesktopAppProps) {
  const [nftDump, setNftDump] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState<RuleForm>({
    chain: "input",
    action: "drop",
    protocol: "tcp",
    dport: "23",
    comment: "block-telnet",
  });
  const [rules, setRules] = useState<RuleForm[]>([]);

  const refresh = useCallback(async () => {
    try {
      const st = await fetchGuestState(node.id);
      if (isLiveGuestState(st)) {
        setNftDump(st.nftables || "(nftables vuoto)");
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, [node.id]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const applyRules = async () => {
    setBusy(true);
    setError(null);
    try {
      const payload = rules.map((r) => ({
        family: "inet",
        chain: r.chain,
        action: r.action,
        protocol: r.protocol || null,
        dport: r.dport ? Number(r.dport) : null,
        comment: r.comment || null,
      }));
      await executeGuestAction({
        nodeId: node.id,
        action: {
          type: "apply_host_firewall_rules",
          rules: payload,
          flushFirst: true,
        },
      });
      await refresh();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  const addLocal = () => {
    setRules((prev) => [...prev, { ...form }]);
  };

  return (
    <div className="desktop-app">
      <h3>Firewall Host (nftables)</h3>
      <div className="config-row">
        <label className="config-field">
          <span>Chain</span>
          <select
            value={form.chain}
            onChange={(e) =>
              setForm((f) => ({ ...f, chain: e.target.value as RuleForm["chain"] }))
            }
          >
            <option value="input">input</option>
            <option value="output">output</option>
          </select>
        </label>
        <label className="config-field">
          <span>Action</span>
          <select
            value={form.action}
            onChange={(e) =>
              setForm((f) => ({
                ...f,
                action: e.target.value as RuleForm["action"],
              }))
            }
          >
            <option value="accept">accept</option>
            <option value="drop">drop</option>
            <option value="reject">reject</option>
          </select>
        </label>
        <label className="config-field">
          <span>Proto</span>
          <input
            value={form.protocol}
            onChange={(e) => setForm((f) => ({ ...f, protocol: e.target.value }))}
          />
        </label>
        <label className="config-field">
          <span>Dport</span>
          <input
            value={form.dport}
            onChange={(e) => setForm((f) => ({ ...f, dport: e.target.value }))}
          />
        </label>
      </div>
      <div className="config-actions">
        <button type="button" className="btn" onClick={addLocal}>
          Aggiungi alla tabella
        </button>
        <button
          type="button"
          className="btn primary"
          disabled={busy || rules.length === 0}
          onClick={() => void applyRules()}
        >
          Applica nftables
        </button>
        <button type="button" className="btn" onClick={() => void refresh()}>
          Ricarica dump
        </button>
      </div>
      <table className="config-table">
        <thead>
          <tr>
            <th>Chain</th>
            <th>Action</th>
            <th>Proto</th>
            <th>Dport</th>
            <th>Comment</th>
          </tr>
        </thead>
        <tbody>
          {rules.length === 0 && (
            <tr>
              <td colSpan={5} className="muted">
                Nessuna regola in bozza
              </td>
            </tr>
          )}
          {rules.map((r, i) => (
            <tr key={i}>
              <td>{r.chain}</td>
              <td>{r.action}</td>
              <td>{r.protocol}</td>
              <td>{r.dport}</td>
              <td>{r.comment}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <pre className="desktop-stats">{nftDump}</pre>
      {error && <p className="config-error">{error}</p>}
    </div>
  );
}
