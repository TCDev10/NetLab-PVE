import {
  PROTOCOL_FILTER_OPTIONS,
  useSimulationStore,
  type ProtocolFilterId,
} from "../../store/useSimulationStore";

export function ProtocolFilterModal() {
  const open = useSimulationStore((s) => s.filterModalOpen);
  const filters = useSimulationStore((s) => s.protocolFilters);
  const setProtocolFilter = useSimulationStore((s) => s.setProtocolFilter);
  const setAllProtocolFilters = useSimulationStore(
    (s) => s.setAllProtocolFilters,
  );
  const openFilterModal = useSimulationStore((s) => s.openFilterModal);

  if (!open) return null;

  return (
    <div
      className="modal-backdrop"
      role="presentation"
      onClick={() => openFilterModal(false)}
    >
      <div
        className="modal modal-wide"
        role="dialog"
        aria-label="Edit Filters"
        onClick={(e) => e.stopPropagation()}
      >
        <h3>Edit Filters</h3>
        <p className="muted">
          Seleziona i protocolli da mostrare nell&apos;Event List e sul canvas.
        </p>
        <div className="filter-grid">
          {PROTOCOL_FILTER_OPTIONS.map((id: ProtocolFilterId) => (
            <label key={id} className="filter-check">
              <input
                type="checkbox"
                checked={filters[id]}
                onChange={(e) => setProtocolFilter(id, e.target.checked)}
              />
              {id}
            </label>
          ))}
        </div>
        <div className="modal-actions">
          <button type="button" onClick={() => setAllProtocolFilters(false)}>
            Nessuno
          </button>
          <button type="button" onClick={() => setAllProtocolFilters(true)}>
            Tutti
          </button>
          <button
            type="button"
            className="primary"
            onClick={() => openFilterModal(false)}
          >
            Applica
          </button>
        </div>
      </div>
    </div>
  );
}
