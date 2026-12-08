import { useMemo, useState } from "react";

import { applyFtthProfile } from "../../api/tauriClient";
import type { FtthPonStandard, Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";

export function FtthConfigPanel({ node }: { node: Node }) {
  const topology = useTopologyStore((s) => s.topology);
  const setError = useTopologyStore((s) => s.setError);
  const isOlt = node.nodeType === "ftth_olt";
  const peers = useMemo(() => {
    if (!topology) return [];
    return topology.nodes.filter((n) =>
      isOlt ? n.nodeType === "ftth_ont" : n.nodeType === "ftth_olt",
    );
  }, [topology, isOlt]);

  const links = useMemo(() => {
    if (!topology) return [];
    return topology.links.filter(
      (l) => l.sourceNodeId === node.id || l.targetNodeId === node.id,
    );
  }, [topology, node.id]);

  const [peerId, setPeerId] = useState(peers[0]?.id ?? "");
  const [linkId, setLinkId] = useState(links[0]?.id ?? "");
  const [standard, setStandard] = useState<FtthPonStandard>(
    node.ftth?.standard ?? "gpon",
  );
  const [serial, setSerial] = useState(
    node.ftth?.serialNumber || `ONT${Date.now().toString().slice(-8)}`,
  );
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);

  const apply = async () => {
    if (!peerId || !linkId) {
      setError("Seleziona peer OLT/ONT e link ottico");
      return;
    }
    setBusy(true);
    setMsg(null);
    try {
      const oltNodeId = isOlt ? node.id : peerId;
      const ontNodeId = isOlt ? peerId : node.id;
      const res = await applyFtthProfile({
        oltNodeId,
        ontNodeId,
        linkId,
        standard,
        ontSerial: serial,
      });
      useTopologyStore.setState((s) => {
        if (!s.topology) return s;
        const nodes = s.topology.nodes.map((n) => {
          if (n.id === res.olt.id) return res.olt;
          if (n.id === res.ont.id) return res.ont;
          return n;
        });
        return { topology: { ...s.topology, nodes } };
      });
      setMsg(res.message);
    } catch (e) {
      setError(e instanceof Error ? e.message : "FTTH apply fallita");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="ftth-panel">
      <h3>FTTH {isOlt ? "OLT" : "ONT"}</h3>
      <p className="muted">
        Profili GPON (2.5/1.25G) e XGS-PON (10/10G) applicati via tc netem +
        autenticazione seriale ONT.
      </p>
      <label>
        Standard PON
        <select
          value={standard}
          disabled={busy}
          onChange={(e) => setStandard(e.target.value as FtthPonStandard)}
        >
          <option value="gpon">GPON 2.5/1.25 Gbps</option>
          <option value="xgs_pon">XGS-PON 10/10 Gbps</option>
        </select>
      </label>
      <label>
        {isOlt ? "ONT peer" : "OLT peer"}
        <select
          value={peerId}
          disabled={busy}
          onChange={(e) => setPeerId(e.target.value)}
        >
          {peers.map((p) => (
            <option key={p.id} value={p.id}>
              {p.name}
            </option>
          ))}
        </select>
      </label>
      <label>
        Link ottico
        <select
          value={linkId}
          disabled={busy}
          onChange={(e) => setLinkId(e.target.value)}
        >
          {links.map((l) => (
            <option key={l.id} value={l.id}>
              {l.id}
            </option>
          ))}
        </select>
      </label>
      <label>
        Seriale ONT
        <input
          value={serial}
          disabled={busy}
          onChange={(e) => setSerial(e.target.value)}
        />
      </label>
      <p className="muted">
        Stato:{" "}
        {node.ftth?.authenticated
          ? `Autenticato (${node.ftth.standard})`
          : "Non autenticato"}
      </p>
      {msg ? <p className="ok-text">{msg}</p> : null}
      <button
        type="button"
        className="primary"
        disabled={busy || !peerId || !linkId}
        onClick={() => void apply()}
      >
        Applica profilo FTTH
      </button>
    </div>
  );
}
