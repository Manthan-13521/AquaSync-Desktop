import { useEffect, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useSearchParams } from "react-router-dom";
import {
  Package,
  Plus,
  ArrowDownToLine,
  ArrowUpFromLine,
  History,
  Search,
  Archive,
  Edit3,
  ChevronLeft,
  ChevronRight,
} from "lucide-react";
import toast from "react-hot-toast";
import { Modal } from "../components/Modal";
import {
  formatMilli,
  ipc,
  parseIpcError,
  parseQtyMilli,
  type InventoryItemRecord,
} from "../lib/ipc";
import { useShortcutListener } from "../lib/shortcuts";

const STOCK_IN_REASONS = ["OPENING_STOCK", "PURCHASE", "RETURN", "ADJUSTMENT"] as const;
const STOCK_OUT_REASONS = ["SALE", "CONSUMPTION", "DAMAGE", "WASTAGE", "ADJUSTMENT"] as const;
const UNIT_PRESETS = ["Pcs", "Kg", "Grams", "Liter", "Box", "Pack", "Dozen", "Meters"];

function computeStockStatus(currentMilli: number, minMilli: number) {
  if (currentMilli <= 0) {
    return { label: "Out Of Stock", cls: "bg-rose-500/15 text-rose-400" };
  }
  if (currentMilli < minMilli) {
    return { label: "Low Stock", cls: "bg-amber-500/15 text-amber-400" };
  }
  if (currentMilli < Math.floor((minMilli * 125) / 100)) {
    return { label: "Near Minimum", cls: "bg-yellow-500/15 text-yellow-400" };
  }
  return { label: "Healthy", cls: "bg-emerald-500/15 text-emerald-400" };
}

export function StockPage() {
  const qc = useQueryClient();
  const [searchParams, setSearchParams] = useSearchParams();
  const [tab, setTab] = useState<"items" | "history">("items");
  const [search, setSearch] = useState("");
  const [page, setPage] = useState(1);
  const [histPage, setHistPage] = useState(1);
  const [showAdd, setShowAdd] = useState(false);

  useEffect(() => {
    if (searchParams.get("shortcut") === "new") {
      setShowAdd(true);
      setSearchParams({}, { replace: true });
    }
  }, [searchParams, setSearchParams]);

  useShortcutListener("stock_entry", () => setShowAdd(true));
  useShortcutListener("new_record", () => setShowAdd(true));

  const [newName, setNewName] = useState("");
  const [newSku, setNewSku] = useState("");
  const [newCat, setNewCat] = useState("General");
  const [newUnit, setNewUnit] = useState("Pcs");
  const [newMin, setNewMin] = useState("10");

  const [editItem, setEditItem] = useState<InventoryItemRecord | null>(null);
  const [editName, setEditName] = useState("");
  const [editCat, setEditCat] = useState("");
  const [editUnit, setEditUnit] = useState("");
  const [editMin, setEditMin] = useState("");

  const [moveModal, setMoveModal] = useState<{ item: InventoryItemRecord; mode: "in" | "out" } | null>(
    null,
  );
  const [moveQty, setMoveQty] = useState("");
  const [moveReason, setMoveReason] = useState("PURCHASE");
  const [moveNotes, setMoveNotes] = useState("");

  const invQuery = useQuery({
    queryKey: ["inventory", search, page],
    queryFn: () => ipc.getInventory(search || undefined, page, 48),
  });

  const histQuery = useQuery({
    queryKey: ["inventory-history", histPage],
    queryFn: () => ipc.getMovementHistory(undefined, histPage, 50),
    enabled: tab === "history",
  });

  const createMut = useMutation({
    mutationFn: () =>
      ipc.createInventoryItem({
        name: newName,
        sku: newSku,
        category: newCat,
        unit: newUnit,
        minimumStockMilli: parseQtyMilli(newMin),
      }),
    onSuccess: () => {
      toast.success("Product created");
      setShowAdd(false);
      setNewName("");
      setNewSku("");
      void qc.invalidateQueries({ queryKey: ["inventory"] });
      void qc.invalidateQueries({ queryKey: ["dashboard-stats"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  const updateMut = useMutation({
    mutationFn: () => {
      if (!editItem) throw new Error("No item");
      return ipc.updateInventoryItem({
        id: editItem.id,
        name: editName,
        category: editCat,
        unit: editUnit,
        minimumStockMilli: parseQtyMilli(editMin),
      });
    },
    onSuccess: () => {
      toast.success("Product updated");
      setEditItem(null);
      void qc.invalidateQueries({ queryKey: ["inventory"] });
      void qc.invalidateQueries({ queryKey: ["dashboard-stats"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  const moveMut = useMutation({
    mutationFn: () => {
      if (!moveModal) throw new Error("No item selected");
      const payload = {
        itemId: moveModal.item.id,
        quantityMilli: parseQtyMilli(moveQty),
        reason: moveReason,
        notes: moveNotes,
        expectedVersion: moveModal.item.version,
      };
      return moveModal.mode === "in" ? ipc.stockIn(payload) : ipc.stockOut(payload);
    },
    onSuccess: () => {
      toast.success("Stock updated");
      setMoveModal(null);
      setMoveQty("");
      setMoveNotes("");
      void qc.invalidateQueries({ queryKey: ["inventory"] });
      void qc.invalidateQueries({ queryKey: ["inventory-history"] });
      void qc.invalidateQueries({ queryKey: ["dashboard-stats"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  const archiveMut = useMutation({
    mutationFn: (id: string) => ipc.archiveInventoryItem(id),
    onSuccess: () => {
      toast.success("Item archived");
      void qc.invalidateQueries({ queryKey: ["inventory"] });
      void qc.invalidateQueries({ queryKey: ["dashboard-stats"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  const kpis = invQuery.data?.kpis;

  return (
    <div className="space-y-6 max-w-7xl mx-auto">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold flex items-center gap-2">
            <Package className="w-6 h-6 text-brand" /> Enterprise Inventory
          </h1>
          <p className="text-sm text-muted">Stock IN/OUT with optimistic concurrency lock & movement trail</p>
        </div>
        <button
          onClick={() => setShowAdd(true)}
          className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium hover:opacity-90"
        >
          <Plus className="w-4 h-4" /> Add Product
        </button>
      </div>

      {/* 4 KPI Cards + Near Minimum + Today's Consumption */}
      <div className="grid grid-cols-2 lg:grid-cols-6 gap-4">
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Total Products</div>
          <div className="text-2xl font-bold mt-1">{kpis?.totalProducts ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Healthy</div>
          <div className="text-2xl font-bold text-emerald-400 mt-1">{kpis?.healthy ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Near Minimum</div>
          <div className="text-2xl font-bold text-yellow-400 mt-1">{kpis?.nearMinimum ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Low Stock</div>
          <div className="text-2xl font-bold text-amber-400 mt-1">{kpis?.lowStock ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Out Of Stock</div>
          <div className="text-2xl font-bold text-rose-400 mt-1">{kpis?.outOfStock ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Today's Consumption</div>
          <div className="text-2xl font-bold font-mono text-brand mt-1">
            {formatMilli(kpis?.todaysConsumptionMilli ?? 0)}
          </div>
        </div>
      </div>

      {/* Tabs & Search */}
      <div className="flex flex-wrap items-center justify-between gap-3 bg-surface p-3.5 rounded-2xl border border-border">
        <div className="flex gap-2">
          <button
            onClick={() => setTab("items")}
            className={`px-3.5 py-1.5 rounded-xl text-xs font-medium ${
              tab === "items" ? "bg-brand text-white" : "bg-surface-hover text-muted"
            }`}
          >
            Products
          </button>
          <button
            onClick={() => setTab("history")}
            className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-medium ${
              tab === "history" ? "bg-brand text-white" : "bg-surface-hover text-muted"
            }`}
          >
            <History className="w-3.5 h-3.5" /> Movement History
          </button>
        </div>
        {tab === "items" && (
          <div className="relative w-64">
            <Search className="w-4 h-4 text-muted absolute left-3 top-2.5" />
            <input
              value={search}
              onChange={(e) => {
                setSearch(e.target.value);
                setPage(1);
              }}
              placeholder="Search name, SKU, category..."
              className="w-full pl-9 pr-3 py-1.5 rounded-xl bg-input border border-input-border text-sm"
            />
          </div>
        )}
      </div>

      {tab === "items" ? (
        <div className="space-y-4">
          <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
            {(invQuery.data?.items ?? []).map((item) => {
              const st = computeStockStatus(item.currentStockMilli, item.minimumStockMilli);
              return (
                <div
                  key={item.id}
                  className="p-5 rounded-2xl bg-surface border border-border flex flex-col justify-between space-y-4"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="font-bold text-base truncate">{item.name}</div>
                      <div className="text-xs text-muted font-mono truncate">
                        SKU: {item.sku} • {item.category}
                      </div>
                    </div>
                    <span className={`px-2 py-0.5 rounded-lg text-[11px] font-semibold shrink-0 ${st.cls}`}>
                      {st.label}
                    </span>
                  </div>

                  <div className="flex items-baseline justify-between bg-background/60 p-3 rounded-xl border border-border">
                    <div>
                      <div className="text-[11px] text-muted">Current Stock</div>
                      <div className="text-2xl font-bold font-mono">
                        {formatMilli(item.currentStockMilli)}{" "}
                        <span className="text-xs font-normal text-muted">{item.unit}</span>
                      </div>
                    </div>
                    <div className="text-right text-xs text-muted">
                      Min: {formatMilli(item.minimumStockMilli)} {item.unit}
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      onClick={() => {
                        setMoveReason("PURCHASE");
                        setMoveModal({ item, mode: "in" });
                      }}
                      className="flex-1 flex items-center justify-center gap-1.5 py-2 rounded-xl bg-emerald-600/15 text-emerald-400 hover:bg-emerald-600/25 text-xs font-semibold"
                    >
                      <ArrowDownToLine className="w-3.5 h-3.5" /> Stock IN
                    </button>
                    <button
                      onClick={() => {
                        setMoveReason("SALE");
                        setMoveModal({ item, mode: "out" });
                      }}
                      className="flex-1 flex items-center justify-center gap-1.5 py-2 rounded-xl bg-rose-600/15 text-rose-400 hover:bg-rose-600/25 text-xs font-semibold"
                    >
                      <ArrowUpFromLine className="w-3.5 h-3.5" /> Stock OUT
                    </button>
                    <button
                      onClick={() => {
                        setEditItem(item);
                        setEditName(item.name);
                        setEditCat(item.category);
                        setEditUnit(item.unit);
                        setEditMin(formatMilli(item.minimumStockMilli));
                      }}
                      title="Edit product"
                      className="p-2 rounded-xl bg-surface-hover text-muted hover:text-brand"
                    >
                      <Edit3 className="w-4 h-4" />
                    </button>
                    <button
                      onClick={() => {
                        if (window.confirm(`Archive product "${item.name}"?`)) {
                          archiveMut.mutate(item.id);
                        }
                      }}
                      title="Archive item"
                      className="p-2 rounded-xl bg-surface-hover text-muted hover:text-rose-400"
                    >
                      <Archive className="w-4 h-4" />
                    </button>
                  </div>
                </div>
              );
            })}
          </div>

          {invQuery.data && invQuery.data.totalPages > 1 && (
            <div className="px-4 py-3 rounded-2xl bg-surface border border-border flex items-center justify-between text-xs text-muted">
              <span>
                Page {invQuery.data.page} of {invQuery.data.totalPages} ({invQuery.data.total} items)
              </span>
              <div className="flex gap-1.5">
                <button
                  disabled={page <= 1}
                  onClick={() => setPage((p) => p - 1)}
                  className="p-1.5 rounded-lg border border-border disabled:opacity-40"
                >
                  <ChevronLeft className="w-4 h-4" />
                </button>
                <button
                  disabled={page >= invQuery.data.totalPages}
                  onClick={() => setPage((p) => p + 1)}
                  className="p-1.5 rounded-lg border border-border disabled:opacity-40"
                >
                  <ChevronRight className="w-4 h-4" />
                </button>
              </div>
            </div>
          )}
        </div>
      ) : (
        <div className="rounded-2xl bg-surface border border-border overflow-hidden">
          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <thead className="bg-background/60 text-xs text-muted uppercase border-b border-border">
                <tr>
                  <th className="text-left px-4 py-3">Txn Code</th>
                  <th className="text-left px-4 py-3">Item</th>
                  <th className="text-left px-4 py-3">Action / Reason</th>
                  <th className="text-right px-4 py-3">Quantity</th>
                  <th className="text-right px-4 py-3">Before → After</th>
                  <th className="text-left px-4 py-3">Notes</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-border">
                {(histQuery.data?.data ?? []).map((m) => (
                  <tr key={m.id} className="hover:bg-surface-hover/50">
                    <td className="px-4 py-3 font-mono text-xs">{m.txnCode}</td>
                    <td className="px-4 py-3 font-medium">{m.itemName}</td>
                    <td className="px-4 py-3 text-xs">
                      <span
                        className={`px-2 py-0.5 rounded font-semibold ${
                          m.action === "STOCK_IN"
                            ? "bg-emerald-500/15 text-emerald-400"
                            : "bg-rose-500/15 text-rose-400"
                        }`}
                      >
                        {m.action}
                      </span>{" "}
                      <span className="text-muted">{m.reason}</span>
                    </td>
                    <td className="px-4 py-3 text-right font-mono font-semibold">
                      {formatMilli(m.quantityMilli)}
                    </td>
                    <td className="px-4 py-3 text-right font-mono text-xs text-muted">
                      {formatMilli(m.previousStockMilli)} → {formatMilli(m.newStockMilli)}
                    </td>
                    <td className="px-4 py-3 text-xs text-muted">{m.notes || "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          {histQuery.data && histQuery.data.totalPages > 1 && (
            <div className="px-4 py-3 border-t border-border flex items-center justify-between text-xs text-muted">
              <span>
                Page {histQuery.data.page} of {histQuery.data.totalPages} ({histQuery.data.total} movements)
              </span>
              <div className="flex gap-1.5">
                <button
                  disabled={histPage <= 1}
                  onClick={() => setHistPage((p) => p - 1)}
                  className="p-1.5 rounded-lg border border-border disabled:opacity-40"
                >
                  <ChevronLeft className="w-4 h-4" />
                </button>
                <button
                  disabled={histPage >= histQuery.data.totalPages}
                  onClick={() => setHistPage((p) => p + 1)}
                  className="p-1.5 rounded-lg border border-border disabled:opacity-40"
                >
                  <ChevronRight className="w-4 h-4" />
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {/* Add Item Modal */}
      <Modal open={showAdd} onClose={() => setShowAdd(false)} title="Add Inventory Product">
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            createMut.mutate();
          }}
          className="space-y-3"
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Product Name *</label>
              <input
                required
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">SKU *</label>
              <input
                required
                value={newSku}
                onChange={(e) => setNewSku(e.target.value)}
                placeholder="AQUA-20L"
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm uppercase"
              />
            </div>
          </div>
          <div className="grid grid-cols-3 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Category</label>
              <input
                value={newCat}
                onChange={(e) => setNewCat(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Unit *</label>
              <input
                list="unit-presets"
                required
                value={newUnit}
                onChange={(e) => setNewUnit(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
              <datalist id="unit-presets">
                {UNIT_PRESETS.map((u) => (
                  <option key={u} value={u} />
                ))}
              </datalist>
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Min Stock</label>
              <input
                required
                type="number"
                step="0.001"
                min="0"
                value={newMin}
                onChange={(e) => setNewMin(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setShowAdd(false)}
              className="px-4 py-2 rounded-xl bg-surface-hover text-sm"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={createMut.isPending}
              className="px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium"
            >
              Save Product
            </button>
          </div>
        </form>
      </Modal>

      {/* Edit Item Modal */}
      <Modal
        open={Boolean(editItem)}
        onClose={() => setEditItem(null)}
        title={`Edit Product — ${editItem?.sku || ""}`}
      >
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            updateMut.mutate();
          }}
          className="space-y-3"
        >
          <div>
            <label className="block text-xs text-muted mb-1">Product Name *</label>
            <input
              required
              value={editName}
              onChange={(e) => setEditName(e.target.value)}
              className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
            />
          </div>
          <div className="grid grid-cols-3 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Category</label>
              <input
                value={editCat}
                onChange={(e) => setEditCat(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Unit *</label>
              <input
                list="unit-presets"
                required
                value={editUnit}
                onChange={(e) => setEditUnit(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Min Stock</label>
              <input
                required
                type="number"
                step="0.001"
                min="0"
                value={editMin}
                onChange={(e) => setEditMin(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setEditItem(null)}
              className="px-4 py-2 rounded-xl bg-surface-hover text-sm"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={updateMut.isPending}
              className="px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium"
            >
              Save Changes
            </button>
          </div>
        </form>
      </Modal>

      {/* Stock IN/OUT Modal */}
      <Modal
        open={Boolean(moveModal)}
        onClose={() => setMoveModal(null)}
        title={moveModal ? `${moveModal.mode === "in" ? "Stock IN" : "Stock OUT"} — ${moveModal.item.name}` : ""}
      >
        <form
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            moveMut.mutate();
          }}
          className="space-y-3"
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Quantity ({moveModal?.item.unit}) *</label>
              <input
                required
                type="number"
                step="0.001"
                min="0.001"
                value={moveQty}
                onChange={(e) => setMoveQty(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Reason *</label>
              <select
                value={moveReason}
                onChange={(e) => setMoveReason(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              >
                {(moveModal?.mode === "in" ? STOCK_IN_REASONS : STOCK_OUT_REASONS).map((r) => (
                  <option key={r} value={r}>
                    {r}
                  </option>
                ))}
              </select>
            </div>
          </div>
          <div>
            <label className="block text-xs text-muted mb-1">Notes</label>
            <input
              value={moveNotes}
              onChange={(e) => setMoveNotes(e.target.value)}
              className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
            />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={() => setMoveModal(null)}
              className="px-4 py-2 rounded-xl bg-surface-hover text-sm"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={moveMut.isPending}
              className={`px-4 py-2 rounded-xl text-white text-sm font-medium ${
                moveModal?.mode === "in" ? "bg-emerald-600" : "bg-rose-600"
              }`}
            >
              Confirm {moveModal?.mode === "in" ? "Stock IN" : "Stock OUT"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
