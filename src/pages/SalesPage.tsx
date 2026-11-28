import { useState, type ChangeEvent, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import { ShoppingCart, Plus, Trash2, Paperclip, Eye, ChevronLeft, ChevronRight } from "lucide-react";
import toast from "react-hot-toast";
import { AttachmentViewer } from "../components/AttachmentViewer";
import { DateRangePickerPopover } from "../components/DateRangePickerPopover";
import { Modal } from "../components/Modal";
import {
  calcLineAmountPaise,
  fileToBase64,
  formatRupees,
  generateIdempotencyKey,
  ipc,
  parseIpcError,
  parseQtyMilli,
  rupeesToPaise,
  todayIST,
} from "../lib/ipc";

interface SaleDraftItem {
  name: string;
  qty: string;
  price: string;
}

export function SalesPage() {
  const qc = useQueryClient();
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [page, setPage] = useState(1);
  const [showModal, setShowModal] = useState(false);
  const [viewAttId, setViewAttId] = useState<string | null>(null);

  const [customerId, setCustomerId] = useState("");
  const [saleType, setSaleType] = useState<"sent" | "received">("sent");
  const [saleDate, setSaleDate] = useState(todayIST());
  const [items, setItems] = useState<SaleDraftItem[]>([{ name: "", qty: "1", price: "" }]);
  const [transportCost, setTransportCost] = useState("0");
  const [paidAmt, setPaidAmt] = useState("0");
  const [attId, setAttId] = useState<string | undefined>();

  const filter = {
    category: "SALE",
    startDate: startDate || undefined,
    endDate: endDate || undefined,
    page,
    limit: 25,
  };

  const salesQuery = useQuery({
    queryKey: ["sales-list", filter],
    queryFn: () => ipc.listTransactions(filter),
  });

  const custSelectorQuery = useQuery({
    queryKey: ["customers-selector"],
    queryFn: () => ipc.listCustomers({ selector: true, page: 1, limit: 1000 }),
  });

  const createMut = useMutation({
    mutationFn: () =>
      ipc.createSale({
        customerId,
        saleType,
        items: items.map((it) => ({
          name: it.name,
          qtyMilli: parseQtyMilli(it.qty),
          pricePaise: rupeesToPaise(it.price),
        })),
        transportationCostPaise: rupeesToPaise(transportCost),
        paidAmountPaise: rupeesToPaise(paidAmt),
        date: saleDate,
        receiptAttachmentId: attId,
        idempotencyKey: generateIdempotencyKey(),
      }),
    onSuccess: () => {
      toast.success("Sale recorded");
      setShowModal(false);
      setItems([{ name: "", qty: "1", price: "" }]);
      setTransportCost("0");
      setPaidAmt("0");
      setAttId(undefined);
      void qc.invalidateQueries({ queryKey: ["sales-list"] });
      void qc.invalidateQueries({ queryKey: ["dashboard-stats"] });
      void qc.invalidateQueries({ queryKey: ["customers"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  const handleReceiptSelect = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    try {
      const b64 = await fileToBase64(file);
      const info = await ipc.storeAttachmentBase64(file.name, b64);
      setAttId(info.id);
      toast.success(`Attached ${info.originalFilename}`);
    } catch (err) {
      toast.error(parseIpcError(err));
    }
  };

  const draftTotal =
    items.reduce((s, it) => s + calcLineAmountPaise(parseQtyMilli(it.qty), rupeesToPaise(it.price)), 0) +
    rupeesToPaise(transportCost);

  return (
    <div className="space-y-5 max-w-7xl mx-auto">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold flex items-center gap-2">
            <ShoppingCart className="w-6 h-6 text-brand" /> Sales Ledger
          </h1>
          <p className="text-sm text-muted">Sent & Received goods ledger entries</p>
        </div>
        <div className="flex items-center gap-2">
          <DateRangePickerPopover
            startDate={startDate}
            endDate={endDate}
            onChange={(s, e) => { setStartDate(s); setEndDate(e); setPage(1); }}
          />
          <button
            onClick={() => setShowModal(true)}
            className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium hover:opacity-90"
          >
            <Plus className="w-4 h-4" /> New Sale Entry
          </button>
        </div>
      </div>

      <div className="rounded-2xl bg-surface border border-border overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-sm">
            <thead className="bg-background/60 text-xs text-muted uppercase border-b border-border">
              <tr>
                <th className="text-left px-4 py-3">Date</th>
                <th className="text-left px-4 py-3">Customer</th>
                <th className="text-left px-4 py-3">Items</th>
                <th className="text-left px-4 py-3">Direction</th>
                <th className="text-right px-4 py-3">Total Amount</th>
                <th className="text-right px-4 py-3">Paid Inline</th>
                <th className="text-right px-4 py-3">Balance Delta</th>
                <th className="text-center px-4 py-3">Receipt</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {salesQuery.isLoading ? (
                <tr><td colSpan={8} className="p-8 text-center text-muted">Loading sales...</td></tr>
              ) : !salesQuery.data || salesQuery.data.data.length === 0 ? (
                <tr><td colSpan={8} className="p-8 text-center text-muted">No sales recorded yet.</td></tr>
              ) : (
                salesQuery.data.data.map((tx) => (
                  <tr key={tx.id} className="hover:bg-surface-hover/50">
                    <td className="px-4 py-3 font-mono text-xs">{tx.txDate}</td>
                    <td className="px-4 py-3 font-medium">
                      <Link to={`/customers/${tx.customerId}`} className="hover:text-brand">
                        {tx.customerName}
                      </Link>
                    </td>
                    <td className="px-4 py-3 text-xs text-muted">
                      {tx.items.length} item{tx.items.length === 1 ? "" : "s"}
                      {tx.items[0] ? ` (${tx.items[0].name}${tx.items.length > 1 ? "…" : ""})` : ""}
                    </td>
                    <td className="px-4 py-3">
                      <span className={`px-2 py-0.5 rounded text-xs font-medium ${
                        tx.transactionType === "sent" ? "bg-brand/15 text-brand" : "bg-amber-500/15 text-amber-400"
                      }`}>
                        {tx.transactionType === "sent" ? "Sent" : "Received"}
                      </span>
                    </td>
                    <td className="px-4 py-3 text-right font-mono font-semibold">{formatRupees(tx.amountPaise)}</td>
                    <td className="px-4 py-3 text-right font-mono text-emerald-400">{formatRupees(tx.paidAmountPaise)}</td>
                    <td className="px-4 py-3 text-right font-mono">{formatRupees(tx.amountPaise - tx.paidAmountPaise)}</td>
                    <td className="px-4 py-3 text-center">
                      {tx.receiptAttachmentId ? (
                        <button onClick={() => setViewAttId(tx.receiptAttachmentId!)} className="text-brand hover:underline inline-flex items-center gap-1 text-xs">
                          <Eye className="w-3.5 h-3.5" /> View
                        </button>
                      ) : "—"}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
        {salesQuery.data && salesQuery.data.totalPages > 1 && (
          <div className="px-4 py-3 border-t border-border flex items-center justify-between text-xs text-muted">
            <span>Page {salesQuery.data.page} of {salesQuery.data.totalPages}</span>
            <div className="flex gap-1.5">
              <button disabled={page <= 1} onClick={() => setPage((p) => p - 1)} className="p-1.5 rounded-lg border border-border disabled:opacity-40"><ChevronLeft className="w-4 h-4" /></button>
              <button disabled={page >= salesQuery.data.totalPages} onClick={() => setPage((p) => p + 1)} className="p-1.5 rounded-lg border border-border disabled:opacity-40"><ChevronRight className="w-4 h-4" /></button>
            </div>
          </div>
        )}
      </div>

      <Modal open={showModal} onClose={() => setShowModal(false)} title="New Sale Entry" maxWidthClass="max-w-2xl">
        <form onSubmit={(e: FormEvent) => { e.preventDefault(); createMut.mutate(); }} className="space-y-4">
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div className="sm:col-span-1">
              <label className="block text-xs text-muted mb-1">Customer *</label>
              <select
                required
                value={customerId}
                onChange={(e) => setCustomerId(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm"
              >
                <option value="">Select customer...</option>
                {(custSelectorQuery.data?.data ?? []).map((c) => (
                  <option key={c.id} value={c.id}>{c.name}</option>
                ))}
              </select>
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Type</label>
              <select value={saleType} onChange={(e) => setSaleType(e.target.value as "sent" | "received")} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm">
                <option value="sent">Product Sent (Sale)</option>
                <option value="received">Product Received (Purchase)</option>
              </select>
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Date (IST)</label>
              <input type="date" value={saleDate} onChange={(e) => setSaleDate(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>

          <div className="space-y-2">
            <div className="flex justify-between items-center">
              <span className="text-xs font-semibold text-muted">Items</span>
              <button type="button" onClick={() => setItems((p) => [...p, { name: "", qty: "1", price: "" }])} className="text-xs text-brand hover:underline">
                + Add Item
              </button>
            </div>
            {items.map((it, idx) => (
              <div key={idx} className="grid grid-cols-12 gap-2 items-center">
                <input required placeholder="Product" value={it.name} onChange={(e) => setItems((p) => p.map((r, i) => (i === idx ? { ...r, name: e.target.value } : r)))} className="col-span-5 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                <input required type="number" step="0.001" min="0.001" placeholder="Qty" value={it.qty} onChange={(e) => setItems((p) => p.map((r, i) => (i === idx ? { ...r, qty: e.target.value } : r)))} className="col-span-3 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                <input required type="number" step="0.01" min="0.01" placeholder="Rate ₹" value={it.price} onChange={(e) => setItems((p) => p.map((r, i) => (i === idx ? { ...r, price: e.target.value } : r)))} className="col-span-3 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                <button type="button" disabled={items.length <= 1} onClick={() => setItems((p) => p.filter((_, i) => i !== idx))} className="col-span-1 p-2 text-rose-400 disabled:opacity-30">
                  <Trash2 className="w-4 h-4" />
                </button>
              </div>
            ))}
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Transport Cost (₹)</label>
              <input type="number" step="0.01" min="0" value={transportCost} onChange={(e) => setTransportCost(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Paid Inline (₹)</label>
              <input type="number" step="0.01" min="0" value={paidAmt} onChange={(e) => setPaidAmt(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>

          <div className="flex items-center justify-between bg-background/60 p-3 rounded-xl border border-border">
            <label className="flex items-center gap-2 text-xs cursor-pointer">
              <Paperclip className="w-4 h-4 text-brand" />
              <span>{attId ? "Receipt attached ✓" : "Attach Receipt (optional)"}</span>
              <input type="file" accept="image/*,application/pdf" className="hidden" onChange={(e) => void handleReceiptSelect(e)} />
            </label>
            <div className="font-mono font-bold text-sm">Total: {formatRupees(draftTotal)}</div>
          </div>

          <div className="flex justify-end gap-2">
            <button type="button" onClick={() => setShowModal(false)} className="px-4 py-2 rounded-xl bg-surface-hover text-sm">Cancel</button>
            <button type="submit" disabled={createMut.isPending} className="px-4 py-2 rounded-xl bg-brand text-white text-sm font-medium">
              {createMut.isPending ? "Recording..." : "Save Sale"}
            </button>
          </div>
        </form>
      </Modal>

      <AttachmentViewer attachmentId={viewAttId} onClose={() => setViewAttId(null)} />
    </div>
  );
}
