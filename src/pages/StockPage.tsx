import { useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Package, Plus, ArrowDownToLine, ArrowUpFromLine, History, Search, Archive } from "lucide-react";
import toast from "react-hot-toast";
import { Modal } from "../components/Modal";
import {
  formatMilli,
  ipc,
  parseIpcError,
  parseQtyMilli,
  type InventoryItemRecord,
} from "../lib/ipc";

const STOCK_IN_REASONS = ["OPENING_STOCK", "PURCHASE", "RETURN", "ADJUSTMENT"] as const;
const STOCK_OUT_REASONS = ["SALE", "CONSUMPTION", "DAMAGE", "WASTAGE", "ADJUSTMENT"] as const;

export function StockPage() {
  const qc = useQueryClient();
  const [tab, setTab] = useState<"items" | "history">("items");
  const [search, setSearch] = useState("");
  const [showAdd, setShowAdd] = useState(false);

  const [newName, setNewName] = useState("");
  const [newSku, setNewSku] = useState("");
  const [newCat, setNewCat] = useState("General");
  const [newUnit, setNewUnit] = useState("Units");
  const [newMin, setNewMin] = useState("10");

  const [moveModal, setMoveModal] = useState<{ item: InventoryItemRecord; mode: "in" | "out" } | null>(null);
  const [moveQty, setMoveQty] = useState("");
  const [moveReason, setMoveReason] = useState("PURCHASE");
  const [moveNotes, setMoveNotes] = useState("");

  const invQuery = useQuery({
    queryKey: ["inventory", search],
    queryFn: () => ipc.getInventory(search || undefined, 1, 100),
  });

  const histQuery = useQuery({
    queryKey: ["inventory-history"],
    queryFn: () => ipc.getMovementHistory(undefined, 1, 100),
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

      {/* 4 KPI Cards + Today's Consumption */}
      <div className="grid grid-cols-2 lg:grid-cols-5 gap-4">
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Total Products</div>
          <div className="text-2xl font-bold mt-1">{kpis?.totalProducts ?? 0}</div>
        </div>
        <div className="p-4 rounded-2xl bg-surface border border-border">
          <div className="text-xs text-muted">Healthy</div>
          <div className="text-2xl font-bold text-emerald-400 mt-1">{kpis?.healthy ?? 0}</div>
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
          <button onClick={() => setTab("items")} className={`px-3.5 py-1.5 rounded-xl text-xs font-medium ${tab === "items" ? "bg-brand text-white" : "bg-surface-hover text-muted"}`}>
            Products
          </button>
          <button onClick={() => setTab("history")} className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-xl text-xs font-medium ${tab === "history" ? "bg-brand text-white" : "bg-surface-hover text-muted"}`}>
            <History className="w-3.5 h-3.5" /> Movement History
          </button>
        </div>
        {tab === "items" && (
          <div className="relative w-64">
            <Search className="w-4 h-4 text-muted absolute left-3 top-2.5" />
            <input value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search name, SKU, category..." className="w-full pl-9 pr-3 py-1.5 rounded-xl bg-input border border-input-border text-sm" />
          </div>
        )}
      </div>

      {tab === "items" ? (
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
          {(invQuery.data?.items ?? []).map((item) => {
            const isOut = item.currentStockMilli <= 0;
            const isLow = !isOut && item.currentStockMilli < item.minimumStockMilli;
            const badge = isOut
              ? "bg-rose-500/15 text-rose-400"
              : isLow
                ? "bg-amber-500/15 text-amber-400"
                : "bg-emerald-500/15 text-emerald-400";
            return (
              <div key={item.id} className="p-5 rounded-2xl bg-surface border border-border flex flex-col justify-between space-y-4">
                <div className="space-y-1">
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="font-bold text-base">{item.name}</div>
                      <div className="text-xs text-muted font-mono">SKU: {item.sku} • {item.category}</div>
                    </div>
                    <span className={`px-2 py-0.5 rounded-lg text-[11px] font-semibold ${badge}`}>
                      {isOut ? "OUT" : isLow ? "LOW" : "OK"}
                    </span>
                  </div>
                </div>

                <div className="flex items-baseline justify-between bg-background/60 p-3 rounded-xl border border-border">
                  <div>
                    <div className="text-[11px] text-muted">Current Stock</div>
                    <div className="text-2xl font-bold font-mono">
                      {formatMilli(item.currentStockMilli)} <span className="text-xs font-normal text-muted">{item.unit}</span>
                    </div>
                  </div>
                  <div className="text-right text-xs text-muted">
                    Min: {formatMilli(item.minimumStockMilli)} {item.unit}
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    onClick={() => { setMoveReason("PURCHASE"); setMoveModal({ item, mode: "in" }); }}
                    className="flex-1 flex items-center justify-center gap-1.5 py-2 rounded-xl bg-emerald-600/15 text-emerald-400 hover:bg-emerald-600/25 text-xs font-semibold"
                  >
                    <ArrowDownToLine className="w-3.5 h-3.5" /> Stock IN
                  </button>
                  <button
                    onClick={() => { setMoveReason("SALE"); setMoveModal({ item, mode: "out" }); }}
                    className="flex-1 flex items-center justify-center gap-1.5 py-2 rounded-xl bg-rose-600/15 text-rose-400 hover:bg-rose-600/25 text-xs font-semibold"
                  >
                    <ArrowUpFromLine className="w-3.5 h-3.5" /> Stock OUT
                  </button>
                  <button
                    onClick={() => archiveMut.mutate(item.id)}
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
      ) : (
        <div className="rounded-2xl bg-surface border border-border overflow-hidden">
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
                    <span className={`px-2 py-0.5 rounded font-semibold ${m.action === "STOCK_IN" ? "bg-emerald-500/15 text-emerald-400" : "bg-rose-500/15 text-rose-400"}`}>
                      {m.action}
                    </span>{" "}
                    <span className="text-muted">{m.reason}</span>
                  </td>
                  <td className="px-4 py-3 text-right font-mono font-semibold">{formatMilli(m.quantityMilli)}</td>
                  <td className="px-4 py-3 text-right font-mono text-xs text-muted">
                    {formatMilli(m.previousStockMilli)} → {formatMilli(m.newStockMilli)}
                  </td>
                  <td className="px-4 py-3 text-xs text-muted">{m.notes || "—"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      {/* Add Item Modal */}
      <Modal open={showAdd} onClose={() => setShowAdd(false)} title="Add Inventory Product">
        <form onSubmit={(e: FormEvent) => { e.preventDefault(); createMut.mutate(); }} className="space-y-3">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Product Name *</label>
              <input required value={newName} onChange={(e) => setNewName(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">SKU *</label>
              <input required value={newSku} onChange={(e) => setNewSku(e.target.value)} placeholder="AQUA-20L" className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm uppercase" />
            </div>
          </div>
          <div className="grid grid-cols-3 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Category</label>
              <input value={newCat} onChange={(e) => setNewCat(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Unit *</label>
              <input required value={newUnit} onChange={(e) => setNewUnit(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Min Stock</label>
              <input required type="number" step="0.001" min="0" value={newMin} onChange={(e) => setNewMin(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" onClick={() => setShowAdd(false)} className="px-4 py-2 rounded-xl bg-surface-hover text-sm">Cancel</button>
            <button type="submit" disabled={createMut.isPending} className="px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium">Save Product</button>
          </div>
        </form>
      </Modal>

      {/* Stock IN/OUT Modal */}
      <Modal
        open={Boolean(moveModal)}
        onClose={() => setMoveModal(null)}
        title={moveModal ? `${moveModal.mode === "in" ? "Stock IN" : "Stock OUT"} — ${moveModal.item.name}` : ""}
      >
        <form onSubmit={(e: FormEvent) => { e.preventDefault(); moveMut.mutate(); }} className="space-y-3">
          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Quantity ({moveModal?.item.unit}) *</label>
              <input required type="number" step="0.001" min="0.001" value={moveQty} onChange={(e) => setMoveQty(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Reason *</label>
              <select value={moveReason} onChange={(e) => setMoveReason(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm">
                {(moveModal?.mode === "in" ? STOCK_IN_REASONS : STOCK_OUT_REASONS).map((r) => (
                  <option key={r} value={r}>{r}</option>
                ))}
              </select>
            </div>
          </div>
          <div>
            <label className="block text-xs text-muted mb-1">Notes</label>
            <input value={moveNotes} onChange={(e) => setMoveNotes(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
          </div>
          <div className="flex justify-end gap-2 pt-2">
            <button type="button" onClick={() => setMoveModal(null)} className="px-4 py-2 rounded-xl bg-surface-hover text-sm">Cancel</button>
            <button type="submit" disabled={moveMut.isPending} className={`px-4 py-2 rounded-xl text-white text-sm font-medium ${moveModal?.mode === "in" ? "bg-emerald-600" : "bg-rose-600"}`}>
              Confirm {moveModal?.mode === "in" ? "Stock IN" : "Stock OUT"}
            </button>
          </div>
        </form>
      </Modal>
    </div>
  );
}
