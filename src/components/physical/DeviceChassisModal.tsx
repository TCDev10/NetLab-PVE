import { useMemo, useState } from "react";

import {
  installHardwareModule,
  removeHardwareModule,
  setNodePower,
} from "../../api/tauriClient";
import type { HardwareModuleType, Node } from "../../types";
import { useTopologyStore } from "../../store/useTopologyStore";
import {
  MODULE_CATALOG,
  slotFormFactorLabel,
} from "./physicalSite";
import { moduleCatalogEntry } from "../../types/schemas";

function isEndpointDevice(node: Node): boolean {
  return (
    node.nodeType === "host" ||
    node.nodeType === "server" ||
    node.nodeType === "cloud"
  );
}

export function DeviceChassisModal({
  node,
  onClose,
  onNodeUpdated,
}: {
  node: Node;
  onClose: () => void;
  onNodeUpdated: (node: Node) => void;
}) {
  const nodeStatuses = useTopologyStore((s) => s.nodeStatuses);
  const links = useTopologyStore((s) => s.topology?.links ?? []);
  const setError = useTopologyStore((s) => s.setError);
  const status = nodeStatuses[node.id]?.status;
  const poweredOn = status === "ready" || status === "booting" || status === "creating";
  const [busy, setBusy] = useState(false);
  const endpoint = isEndpointDevice(node);
  const [face, setFace] = useState<"front" | "rear">(endpoint ? "rear" : "front");
  const [dragModule, setDragModule] = useState<HardwareModuleType | null>(null);

  const slots = node.physical?.chassisSlots ?? [];

  const catalogByGroup = useMemo(() => {
    return {
      copper: MODULE_CATALOG.filter((m) => m.group === "copper"),
      fiber: MODULE_CATALOG.filter((m) => m.group === "fiber"),
      wifi: MODULE_CATALOG.filter((m) => m.group === "wifi"),
      converter: MODULE_CATALOG.filter((m) => m.group === "converter"),
    };
  }, []);

  const slotHasCable = (slotId: string): boolean => {
    const slot = slots.find((s) => s.id === slotId);
    if (!slot?.interfaceId) return false;
    return links.some(
      (l) =>
        (l.sourceNodeId === node.id &&
          (l.sourceInterfaceId === slot.interfaceId ||
            l.sourceInterfaceId.includes(slot.interfaceId!))) ||
        (l.targetNodeId === node.id &&
          (l.targetInterfaceId === slot.interfaceId ||
            l.targetInterfaceId.includes(slot.interfaceId!))),
    );
  };

  const togglePower = async () => {
    setBusy(true);
    try {
      const ev = await setNodePower(node.id, !poweredOn);
      useTopologyStore.setState((s) => ({
        nodeStatuses: { ...s.nodeStatuses, [node.id]: ev },
      }));
    } catch (e) {
      setError(e instanceof Error ? e.message : "Power fallita");
    } finally {
      setBusy(false);
    }
  };

  const install = async (slotId: string, moduleType: HardwareModuleType) => {
    if (poweredOn) {
      setError(
        "Spegni il dispositivo tramite l'interruttore fisico prima di modificare i moduli",
      );
      return;
    }
    setBusy(true);
    try {
      const res = await installHardwareModule({
        nodeId: node.id,
        slotId,
        moduleType,
      });
      onNodeUpdated(res.node);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Installazione modulo fallita");
    } finally {
      setBusy(false);
      setDragModule(null);
    }
  };

  const remove = async (slotId: string) => {
    if (poweredOn) {
      setError(
        "Spegni il dispositivo tramite l'interruttore fisico prima di modificare i moduli",
      );
      return;
    }
    if (slotHasCable(slotId)) {
      setError("Scollega il cavo dalla porta prima di rimuovere o sostituire il modulo");
      return;
    }
    setBusy(true);
    try {
      const res = await removeHardwareModule({ nodeId: node.id, slotId });
      onNodeUpdated(res.node);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Rimozione modulo fallita");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal modal-wide chassis-modal"
        role="dialog"
        aria-label="Chassis dispositivo"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="pdu-header">
          <h3>
            Vista Fisica: {node.name} ({endpoint ? "Workstation/Server" : "Router/Switch"})
          </h3>
          <button type="button" onClick={onClose}>
            Chiudi
          </button>
        </div>

        <div className="chassis-power-row">
          <span className="muted">Alimentazione</span>
          <button
            type="button"
            className={`power-toggle ${poweredOn ? "on" : "off"}`}
            disabled={busy}
            onClick={() => void togglePower()}
          >
            {poweredOn ? "ON" : "OFF"}
          </button>
          {poweredOn ? (
            <span className="warn-text">
              Spegni il PC/dispositivo per cambiare NIC o transceiver
            </span>
          ) : (
            <span className="muted">Moduli modificabili</span>
          )}
        </div>

        <div className="pdu-tabs">
          <button
            type="button"
            className={face === "front" ? "active" : ""}
            onClick={() => setFace("front")}
          >
            Fronte
          </button>
          <button
            type="button"
            className={face === "rear" ? "active" : ""}
            onClick={() => setFace("rear")}
          >
            Retro
          </button>
        </div>

        <div className="chassis-layout">
          <section className="chassis-panel">
            <h4>
              {endpoint
                ? `Pannello ${face === "rear" ? "posteriore" : "anteriore"} & Slot PCIe`
                : `Frontale cage SFP/QSFP (${face})`}
            </h4>
            <div className="chassis-slots">
              {slots.map((slot) => {
                const entry = moduleCatalogEntry(slot.module);
                const cabled = slotHasCable(slot.id);
                return (
                  <div
                    key={slot.id}
                    className={`chassis-slot ${slot.module ? "filled" : "empty"} ${cabled ? "cabled" : ""}`}
                    onDragOver={(e) => {
                      if (!poweredOn) e.preventDefault();
                    }}
                    onDrop={(e) => {
                      e.preventDefault();
                      const mod =
                        dragModule ||
                        (e.dataTransfer.getData("moduleType") as HardwareModuleType);
                      if (mod) void install(slot.id, mod);
                    }}
                  >
                    <div className="chassis-slot-head">
                      <strong>{slot.label}</strong>
                      <span className="slot-ff">{slotFormFactorLabel(slot.formFactor)}</span>
                    </div>
                    {slot.module && entry ? (
                      <>
                        <div className="nic-badges">
                          <span className="speed-badge">{entry.badge}</span>
                          <span className="connector-badge">{entry.connector}</span>
                        </div>
                        <span className="nic-label">{entry.label}</span>
                        <span className="muted">{slot.interfaceId}</span>
                        {cabled ? (
                          <span className="warn-text">Cavo collegato</span>
                        ) : null}
                        <button
                          type="button"
                          disabled={busy || poweredOn || cabled}
                          onClick={() => void remove(slot.id)}
                          title={
                            cabled
                              ? "Scollega il cavo prima di rimuovere il modulo"
                              : "Rimuovi modulo"
                          }
                        >
                          Rimuovi
                        </button>
                      </>
                    ) : (
                      <span className="muted">
                        {poweredOn
                          ? "Bloccato (device ON)"
                          : "Slot libero — trascina un modulo"}
                      </span>
                    )}
                  </div>
                );
              })}
            </div>
          </section>

          <section className="chassis-catalog">
            <h4>Catalogo Moduli NIC / Transceiver</h4>
            <div className="catalog-group">
              <span className="catalog-group-title">Rame RJ45</span>
              <div className="module-palette">
                {catalogByGroup.copper.map((m) => (
                  <ModuleChip
                    key={m.type}
                    entry={m}
                    poweredOn={poweredOn}
                    busy={busy}
                    onDragStart={(t) => setDragModule(t)}
                  />
                ))}
              </div>
            </div>
            <div className="catalog-group">
              <span className="catalog-group-title">Fibra Ottica (SFP / QSFP)</span>
              <div className="module-palette">
                {catalogByGroup.fiber.map((m) => (
                  <ModuleChip
                    key={m.type}
                    entry={m}
                    poweredOn={poweredOn}
                    busy={busy}
                    onDragStart={(t) => setDragModule(t)}
                  />
                ))}
              </div>
            </div>
            <div className="catalog-group">
              <span className="catalog-group-title">Wireless / Converter</span>
              <div className="module-palette">
                {[...catalogByGroup.wifi, ...catalogByGroup.converter].map((m) => (
                  <ModuleChip
                    key={m.type}
                    entry={m}
                    poweredOn={poweredOn}
                    busy={busy}
                    onDragStart={(t) => setDragModule(t)}
                  />
                ))}
              </div>
            </div>
            <p className="muted chassis-hint">
              Trascina un modulo in uno slot compatibile. Rame↔Fibra richiede Media Converter.
            </p>
          </section>
        </div>

        <div className="iface-list">
          <h4>Interfacce</h4>
          <ul>
            {node.interfaces.map((i) => {
              const slot = slots.find((s) => s.interfaceId === i.id);
              const entry = moduleCatalogEntry(slot?.module);
              return (
                <li key={i.id}>
                  <code>{i.name}</code> · {i.media}
                  {entry ? ` · ${entry.badge} ${entry.connector}` : ""}
                  {i.ipv4 ? ` · ${i.ipv4}` : ""}
                </li>
              );
            })}
          </ul>
        </div>
      </div>
    </div>
  );
}

function ModuleChip({
  entry,
  poweredOn,
  busy,
  onDragStart,
}: {
  entry: (typeof MODULE_CATALOG)[number];
  poweredOn: boolean;
  busy: boolean;
  onDragStart: (t: HardwareModuleType) => void;
}) {
  return (
    <div
      className={`module-chip ${poweredOn ? "disabled" : ""}`}
      draggable={!poweredOn && !busy}
      onDragStart={(e) => {
        onDragStart(entry.type);
        e.dataTransfer.setData("moduleType", entry.type);
      }}
      title={
        poweredOn
          ? "Spegni il dispositivo tramite l'interruttore fisico prima di modificare i moduli"
          : `${entry.label} · ${entry.connector} · max ${entry.badge}`
      }
    >
      <span className="speed-badge">{entry.badge}</span>
      <span>{entry.label}</span>
    </div>
  );
}
