import { useEffect, useState } from "react";

import type { LinkDegradation } from "../types";
import { useTopologyStore } from "../store/useTopologyStore";

export function LinkDegradationPopover() {
  const selectedLinkId = useTopologyStore((s) => s.selectedLinkId);
  const link = useTopologyStore((s) =>
    selectedLinkId ? s.getLink(selectedLinkId) : undefined,
  );
  const updateDegradation = useTopologyStore((s) => s.updateDegradation);
  const selectLink = useTopologyStore((s) => s.selectLink);
  const busy = useTopologyStore((s) => s.busy);

  const [form, setForm] = useState<LinkDegradation>({
    latencyMs: 0,
    jitterMs: 0,
    packetLossPercent: 0,
    bandwidthMbps: 1000,
    corruptionPercent: 0,
  });

  useEffect(() => {
    if (link?.degradation) {
      setForm({ ...link.degradation });
    } else if (link) {
      setForm({
        latencyMs: 2,
        jitterMs: 0,
        packetLossPercent: 0,
        bandwidthMbps: 1000,
        corruptionPercent: 0,
      });
    }
  }, [link]);

  if (!selectedLinkId || !link) return null;

  const apply = () => {
    void updateDegradation(selectedLinkId, form);
  };

  return (
    <div className="link-popover" role="dialog" aria-label="Degrado link tc netem">
      <header>
        <strong>Link {link.id}</strong>
        <button type="button" onClick={() => selectLink(null)} aria-label="Chiudi">
          ×
        </button>
      </header>
      <p className="muted">
        {link.sourceNodeId} ↔ {link.targetNodeId}
      </p>
      <label>
        Banda (Mbps)
        <input
          type="number"
          min={0}
          step={1}
          value={form.bandwidthMbps ?? 0}
          disabled={busy}
          onChange={(e) =>
            setForm((f) => ({
              ...f,
              bandwidthMbps: Number(e.target.value),
            }))
          }
        />
      </label>
      <label>
        Latenza (ms)
        <input
          type="number"
          min={0}
          step={0.1}
          value={form.latencyMs}
          disabled={busy}
          onChange={(e) =>
            setForm((f) => ({ ...f, latencyMs: Number(e.target.value) }))
          }
        />
      </label>
      <label>
        Jitter (ms)
        <input
          type="number"
          min={0}
          step={0.1}
          value={form.jitterMs}
          disabled={busy}
          onChange={(e) =>
            setForm((f) => ({ ...f, jitterMs: Number(e.target.value) }))
          }
        />
      </label>
      <label>
        Packet loss (%)
        <input
          type="number"
          min={0}
          max={100}
          step={0.1}
          value={form.packetLossPercent}
          disabled={busy}
          onChange={(e) =>
            setForm((f) => ({
              ...f,
              packetLossPercent: Number(e.target.value),
            }))
          }
        />
      </label>
      <button type="button" className="primary" disabled={busy} onClick={apply}>
        Applica tc netem
      </button>
    </div>
  );
}
