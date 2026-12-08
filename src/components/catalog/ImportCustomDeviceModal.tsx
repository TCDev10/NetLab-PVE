import { open } from "@tauri-apps/plugin-dialog";
import { useState } from "react";

import {
  importCustomOciDevice,
  importCustomQemuDevice,
  type CustomDeviceSpec,
} from "../../api/tauriClient";

interface Props {
  open: boolean;
  onClose: () => void;
  onImported: (device: CustomDeviceSpec) => void;
}

type Tab = "qemu" | "oci";

export function ImportCustomDeviceModal({
  open: isOpen,
  onClose,
  onImported,
}: Props) {
  const [tab, setTab] = useState<Tab>("qemu");
  const [label, setLabel] = useState("");
  const [category, setCategory] = useState("router");
  const [sourcePath, setSourcePath] = useState("");
  const [imageRef, setImageRef] = useState("nginx:alpine");
  const [ramMb, setRamMb] = useState("512");
  const [nicCount, setNicCount] = useState("4");
  const [serial, setSerial] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!isOpen) return null;

  const pickFile = async () => {
    const selected = await open({
      multiple: false,
      filters: [
        { name: "QEMU disk", extensions: ["qcow2", "vmdk", "img", "raw"] },
      ],
    });
    if (!selected || Array.isArray(selected)) return;
    setSourcePath(selected);
    if (!label) {
      const base = selected.replace(/\\/g, "/").split("/").pop() ?? "";
      setLabel(base.replace(/\.(qcow2|vmdk|img|raw)$/i, ""));
    }
  };

  const submit = async () => {
    setBusy(true);
    setError(null);
    try {
      if (tab === "qemu") {
        const d = await importCustomQemuDevice({
          label,
          category,
          sourcePath,
          ramMb: Number(ramMb) || 512,
          nicCount: Number(nicCount) || 4,
          serialConsole: serial,
        });
        onImported(d);
        onClose();
      } else {
        const d = await importCustomOciDevice({
          label: label || imageRef,
          imageRef,
          ramMb: Number(ramMb) || 256,
          nicCount: Number(nicCount) || 1,
        });
        onImported(d);
        onClose();
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true">
      <div className="modal import-custom-modal">
        <header className="modal-header">
          <h2>Importa dispositivo custom</h2>
          <button type="button" className="btn" onClick={onClose}>
            Chiudi
          </button>
        </header>
        <div className="modal-body">
          <div className="form-row">
            <button
              type="button"
              className={tab === "qemu" ? "btn primary" : "btn"}
              onClick={() => setTab("qemu")}
            >
              QEMU (.qcow2 / IOSv / CHR / VyOS)
            </button>
            <button
              type="button"
              className={tab === "oci" ? "btn primary" : "btn"}
              onClick={() => setTab("oci")}
            >
              Docker / OCI (App Host)
            </button>
          </div>

          <label className="config-field">
            <span>Nome dispositivo</span>
            <input
              value={label}
              disabled={busy}
              onChange={(e) => setLabel(e.target.value)}
              placeholder={tab === "qemu" ? "Cisco IOSv" : "Pi-hole"}
            />
          </label>

          {tab === "qemu" ? (
            <>
              <label className="config-field">
                <span>Categoria</span>
                <select
                  value={category}
                  disabled={busy}
                  onChange={(e) => setCategory(e.target.value)}
                >
                  <option value="router">Router</option>
                  <option value="switch">Switch</option>
                  <option value="firewall">Firewall</option>
                  <option value="other">Altro</option>
                </select>
              </label>
              <label className="config-field">
                <span>File disco</span>
                <div className="form-row">
                  <input value={sourcePath} readOnly placeholder="Seleziona .qcow2…" />
                  <button type="button" className="btn" disabled={busy} onClick={() => void pickFile()}>
                    Sfoglia…
                  </button>
                </div>
              </label>
              <label className="config-check">
                <input
                  type="checkbox"
                  checked={serial}
                  disabled={busy}
                  onChange={(e) => setSerial(e.target.checked)}
                />
                Console seriale
              </label>
            </>
          ) : (
            <label className="config-field">
              <span>Image OCI</span>
              <input
                value={imageRef}
                disabled={busy}
                onChange={(e) => setImageRef(e.target.value)}
                placeholder="nginx:alpine"
              />
            </label>
          )}

          <div className="fw-grid">
            <label>
              RAM MB
              <input
                value={ramMb}
                disabled={busy}
                onChange={(e) => setRamMb(e.target.value)}
              />
            </label>
            <label>
              NIC
              <input
                value={nicCount}
                disabled={busy}
                onChange={(e) => setNicCount(e.target.value)}
              />
            </label>
          </div>

          {error && <p className="config-error">{error}</p>}
        </div>
        <footer className="modal-footer">
          <button type="button" className="btn" disabled={busy} onClick={onClose}>
            Annulla
          </button>
          <button
            type="button"
            className="btn primary"
            disabled={
              busy ||
              (tab === "qemu" ? !sourcePath || !label : !imageRef.trim())
            }
            onClick={() => void submit()}
          >
            Aggiungi al catalogo
          </button>
        </footer>
      </div>
    </div>
  );
}
