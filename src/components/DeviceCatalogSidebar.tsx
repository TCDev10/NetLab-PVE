import { useCallback, useEffect, useMemo, useState } from "react";

import {
  listCustomDevices,
  type CustomDeviceSpec,
} from "../api/tauriClient";
import { DeviceKindIcon } from "../assets/icons/netlabIcons";
import {
  CATALOG_CATEGORIES,
  CATALOG_DEVICES,
  type CatalogDevice,
} from "../catalog/devices";
import { ImportCustomDeviceModal } from "./catalog/ImportCustomDeviceModal";

const DRAG_MIME = "application/x-netlab-device";

function customToCatalog(d: CustomDeviceSpec): CatalogDevice {
  const category =
    d.category === "app_host" || d.category === "other" ? "end" : "network";
  const nodeType =
    d.category === "router"
      ? "router"
      : d.category === "switch"
        ? "switch"
        : d.category === "firewall"
          ? "firewall"
          : "host";
  const kind =
    d.category === "router"
      ? "router"
      : d.category === "switch"
        ? "switch_l2"
        : d.category === "firewall"
          ? "firewall"
          : "server";
  return {
    id: d.id,
    label: d.label,
    category,
    nodeType,
    kind,
    icon: d.icon || (d.kind === "oci_container" ? "server" : "server"),
  };
}

export function DeviceCatalogSidebar() {
  const [open, setOpen] = useState<Record<string, boolean>>({
    network: true,
    end: true,
    iot: false,
    custom: true,
  });
  const [custom, setCustom] = useState<CustomDeviceSpec[]>([]);
  const [importOpen, setImportOpen] = useState(false);

  const refreshCustom = useCallback(async () => {
    try {
      setCustom(await listCustomDevices());
    } catch {
      setCustom([]);
    }
  }, []);

  useEffect(() => {
    void refreshCustom();
  }, [refreshCustom]);

  const byCategory = useMemo(() => {
    const map: Record<string, CatalogDevice[]> = {
      network: [],
      end: [],
      iot: [],
    };
    for (const d of CATALOG_DEVICES) {
      map[d.category].push(d);
    }
    return map;
  }, []);

  const customCatalog = useMemo(() => custom.map(customToCatalog), [custom]);

  return (
    <aside className="catalog cpt-catalog" aria-label="Catalogo dispositivi">
      <h2>Component Box</h2>
      {CATALOG_CATEGORIES.map((cat) => (
        <div key={cat.id} className="catalog-section">
          <button
            type="button"
            className="catalog-section-toggle"
            onClick={() =>
              setOpen((o) => ({ ...o, [cat.id]: !o[cat.id] }))
            }
          >
            {open[cat.id] ? "▾" : "▸"} {cat.label}
          </button>
          {open[cat.id] ? (
            <ul className="catalog-list">
              {byCategory[cat.id].map((device) => (
                <li key={device.id}>
                  <div
                    className="catalog-item"
                    draggable
                    title={`Trascina ${device.label} sul canvas`}
                    onDragStart={(e) => {
                      e.dataTransfer.setData(DRAG_MIME, JSON.stringify(device));
                      e.dataTransfer.effectAllowed = "copy";
                    }}
                  >
                    <span className="catalog-icon" aria-hidden>
                      <DeviceKindIcon kind={device.kind} />
                    </span>
                    <span>{device.label}</span>
                  </div>
                </li>
              ))}
            </ul>
          ) : null}
        </div>
      ))}

      <div className="catalog-section">
        <button
          type="button"
          className="catalog-section-toggle"
          onClick={() => setOpen((o) => ({ ...o, custom: !o.custom }))}
        >
          {open.custom ? "▾" : "▸"} Custom (QEMU / Docker)
        </button>
        {open.custom ? (
          <>
            <ul className="catalog-list">
              {customCatalog.map((device) => (
                <li key={device.id}>
                  <div
                    className="catalog-item"
                    draggable
                    title={`Trascina ${device.label} sul canvas`}
                    onDragStart={(e) => {
                      e.dataTransfer.setData(
                        DRAG_MIME,
                        JSON.stringify(device),
                      );
                      e.dataTransfer.effectAllowed = "copy";
                    }}
                  >
                    <span className="catalog-icon" aria-hidden>
                      <DeviceKindIcon kind={device.kind} />
                    </span>
                    <span>{device.label}</span>
                  </div>
                </li>
              ))}
              {customCatalog.length === 0 && (
                <li className="muted catalog-hint">Nessun dispositivo custom</li>
              )}
            </ul>
            <button
              type="button"
              className="btn catalog-import-btn"
              onClick={() => setImportOpen(true)}
            >
              + Importa immagine…
            </button>
          </>
        ) : null}
      </div>

      <p className="catalog-hint">Trascina un dispositivo sul canvas</p>

      <ImportCustomDeviceModal
        open={importOpen}
        onClose={() => setImportOpen(false)}
        onImported={() => void refreshCustom()}
      />
    </aside>
  );
}

export { DRAG_MIME };
