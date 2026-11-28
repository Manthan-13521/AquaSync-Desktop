import { useEffect, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FileText, Plus, Trash2, Printer, Download } from "lucide-react";
import toast from "react-hot-toast";
import { useAuth } from "../lib/auth";
import {
  calcLineAmountPaise,
  calcTaxPaise,
  downloadExportResult,
  formatRupees,
  ipc,
  numberToWordsIndian,
  parseIpcError,
  parseQtyMilli,
  rupeesToPaise,
  todayIST,
} from "../lib/ipc";

interface DraftLine {
  desc: string;
  hsn: string;
  qty: string;
  rate: string;
}

export function InvoicePage() {
  const { profile } = useAuth();
  const qc = useQueryClient();

  const [invoiceNumber, setInvoiceNumber] = useState(`INV-${Date.now().toString().slice(-6)}`);
  const [invoiceDate, setInvoiceDate] = useState(todayIST());
  const [dcNumber, setDcNumber] = useState("");
  const [orderNumber, setOrderNumber] = useState("");
  const [vehicleNumber, setVehicleNumber] = useState("");
  const [waybillNumber, setWaybillNumber] = useState("");
  const [bdesc, setBdesc] = useState("");

  const [customerId, setCustomerId] = useState("");
  const [customerName, setCustomerName] = useState("");
  const [customerBusinessName, setCustomerBusinessName] = useState("");
  const [customerAddr1, setCustomerAddr1] = useState("");
  const [customerAddr2, setCustomerAddr2] = useState("");
  const [customerGst, setCustomerGst] = useState("");

  const [cgstPct, setCgstPct] = useState("9");
  const [sgstPct, setSgstPct] = useState("9");
  const [igstPct, setIgstPct] = useState("0");

  const [bankName, setBankName] = useState("");
  const [bankBranch, setBankBranch] = useState("");
  const [bankAccount, setBankAccount] = useState("");
  const [bankIfsc, setBankIfsc] = useState("");

  const [products, setProducts] = useState<DraftLine[]>([{ desc: "", hsn: "", qty: "1", rate: "" }]);

  useEffect(() => {
    if (!profile) return;
    setBdesc((prev) => prev || profile.invoiceDescription);
    setCgstPct((profile.cgstBps / 100).toString());
    setSgstPct((profile.sgstBps / 100).toString());
    setIgstPct((profile.igstBps / 100).toString());
    setBankName((prev) => prev || profile.bankName);
    setBankBranch((prev) => prev || profile.bankBranch);
    setBankAccount((prev) => prev || profile.bankAccount);
    setBankIfsc((prev) => prev || profile.bankIfsc);
  }, [profile]);

  const customersQuery = useQuery({
    queryKey: ["customers-selector"],
    queryFn: () => ipc.listCustomers({ selector: true, page: 1, limit: 1000 }),
  });

  const vehiclesQuery = useQuery({
    queryKey: ["vehicles"],
    queryFn: () => ipc.listVehicles(),
  });

  const recentInvoicesQuery = useQuery({
    queryKey: ["invoices-list"],
    queryFn: () => ipc.listInvoices(10),
  });

  const handleSelectCustomer = (cid: string) => {
    setCustomerId(cid);
    const c = customersQuery.data?.data.find((x) => x.id === cid);
    if (!c) return;
    setCustomerName(c.name);
    setCustomerBusinessName(c.businessName);
    setCustomerGst(c.gstNumber);
    const lines = c.address.split(/\n|,/);
    setCustomerAddr1(lines[0]?.trim() || "");
    setCustomerAddr2(lines.slice(1).join(", ").trim());
  };

  const subtotalPaise = products.reduce(
    (sum, p) => sum + calcLineAmountPaise(parseQtyMilli(p.qty), rupeesToPaise(p.rate)),
    0,
  );
  const cgstBps = Math.round((parseFloat(cgstPct) || 0) * 100);
  const sgstBps = Math.round((parseFloat(sgstPct) || 0) * 100);
  const igstBps = Math.round((parseFloat(igstPct) || 0) * 100);
  const cgstPaise = calcTaxPaise(subtotalPaise, cgstBps);
  const sgstPaise = calcTaxPaise(subtotalPaise, sgstBps);
  const igstPaise = calcTaxPaise(subtotalPaise, igstBps);
  const grandTotalPaise = subtotalPaise + cgstPaise + sgstPaise + igstPaise;

  const generateMut = useMutation({
    mutationFn: () =>
      ipc.generateInvoicePdf({
        invoiceNumber,
        invoiceDate,
        dcNumber,
        orderNumber,
        vehicleNumber,
        waybillNumber,
        customerId: customerId || undefined,
        customerName,
        customerBusinessName,
        customerAddr1,
        customerAddr2,
        customerGst,
        bdesc,
        cgstBps,
        sgstBps,
        igstBps,
        bankName,
        bankBranch,
        bankAccount,
        bankIfsc,
        products: products.map((p) => ({
          desc: p.desc,
          hsn: p.hsn,
          qtyMilli: parseQtyMilli(p.qty),
          ratePaise: rupeesToPaise(p.rate),
        })),
      }),
    onSuccess: ([exportRes]) => {
      downloadExportResult(exportRes);
      toast.success(`Generated & saved ${exportRes.filename}`);
      void qc.invalidateQueries({ queryKey: ["invoices-list"] });
    },
    onError: (e) => toast.error(parseIpcError(e)),
  });

  return (
    <div className="space-y-6 max-w-7xl mx-auto">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-bold flex items-center gap-2">
            <FileText className="w-6 h-6 text-brand" /> GST Tax Invoice Generator
          </h1>
          <p className="text-sm text-muted">Offline A4 Tax Invoice PDF generator with Indian number-to-words</p>
        </div>
        <button
          type="button"
          onClick={() => window.print()}
          className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-surface border border-border hover:bg-surface-hover text-sm"
        >
          <Printer className="w-4 h-4" /> Print Preview
        </button>
      </div>

      <form onSubmit={(e: FormEvent) => { e.preventDefault(); generateMut.mutate(); }} className="grid grid-cols-1 lg:grid-cols-3 gap-6">
        {/* Left Form */}
        <div className="lg:col-span-2 space-y-5">
          {/* Seller Summary + Subtitle */}
          <div className="p-5 rounded-2xl bg-surface border border-border space-y-3">
            <div className="flex justify-between items-start">
              <div>
                <div className="font-bold text-base">{profile?.name}</div>
                <div className="text-xs text-muted">{profile?.address} • GSTIN: {profile?.gstNumber || "Not configured"}</div>
              </div>
              <span className="text-[11px] text-brand bg-brand/10 px-2.5 py-1 rounded-lg">From Settings DB</span>
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Invoice Subtitle / Business Description</label>
              <input value={bdesc} onChange={(e) => setBdesc(e.target.value)} placeholder="Manufacturers & Suppliers of Packaged Drinking Water" className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>

          {/* Invoice & Transport Meta */}
          <div className="p-5 rounded-2xl bg-surface border border-border grid grid-cols-2 sm:grid-cols-3 gap-3">
            <div>
              <label className="block text-xs text-muted mb-1">Invoice Number *</label>
              <input required value={invoiceNumber} onChange={(e) => setInvoiceNumber(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Invoice Date *</label>
              <input required type="date" value={invoiceDate} onChange={(e) => setInvoiceDate(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Vehicle Number</label>
              <input list="vehicle-plates" value={vehicleNumber} onChange={(e) => setVehicleNumber(e.target.value)} placeholder="Select or type plate" className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm uppercase" />
              <datalist id="vehicle-plates">
                {(vehiclesQuery.data ?? []).map((v) => (
                  <option key={v.id} value={v.vehicleNumber}>{v.ownerName}</option>
                ))}
              </datalist>
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">DC Number</label>
              <input value={dcNumber} onChange={(e) => setDcNumber(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Order Number</label>
              <input value={orderNumber} onChange={(e) => setOrderNumber(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
            <div>
              <label className="block text-xs text-muted mb-1">Waybill Number</label>
              <input value={waybillNumber} onChange={(e) => setWaybillNumber(e.target.value)} className="w-full px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>

          {/* Buyer Details */}
          <div className="p-5 rounded-2xl bg-surface border border-border space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-semibold text-sm">Bill To (Customer)</span>
              <select value={customerId} onChange={(e) => handleSelectCustomer(e.target.value)} className="px-3 py-1.5 rounded-xl bg-input border border-input-border text-xs">
                <option value="">Auto-fill from Customer...</option>
                {(customersQuery.data?.data ?? []).map((c) => (
                  <option key={c.id} value={c.id}>{c.name}{c.businessName ? ` (${c.businessName})` : ""}</option>
                ))}
              </select>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <input required placeholder="Customer Name *" value={customerName} onChange={(e) => setCustomerName(e.target.value)} className="px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
              <input placeholder="Business Name" value={customerBusinessName} onChange={(e) => setCustomerBusinessName(e.target.value)} className="px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
              <input placeholder="Customer GSTIN" value={customerGst} onChange={(e) => setCustomerGst(e.target.value)} className="px-3 py-2 rounded-xl bg-input border border-input-border text-sm uppercase" />
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <input placeholder="Address Line 1" value={customerAddr1} onChange={(e) => setCustomerAddr1(e.target.value)} className="px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
              <input placeholder="Address Line 2 / City" value={customerAddr2} onChange={(e) => setCustomerAddr2(e.target.value)} className="px-3 py-2 rounded-xl bg-input border border-input-border text-sm" />
            </div>
          </div>

          {/* Line Items */}
          <div className="p-5 rounded-2xl bg-surface border border-border space-y-3">
            <div className="flex justify-between items-center">
              <span className="font-semibold text-sm">Invoice Products</span>
              <button type="button" onClick={() => setProducts((p) => [...p, { desc: "", hsn: "", qty: "1", rate: "" }])} className="flex items-center gap-1 text-xs text-brand hover:underline">
                <Plus className="w-3.5 h-3.5" /> Add Product Line
              </button>
            </div>
            {products.map((line, idx) => {
              const amt = calcLineAmountPaise(parseQtyMilli(line.qty), rupeesToPaise(line.rate));
              return (
                <div key={idx} className="grid grid-cols-12 gap-2 items-center">
                  <input required placeholder="Description" value={line.desc} onChange={(e) => setProducts((p) => p.map((r, i) => (i === idx ? { ...r, desc: e.target.value } : r)))} className="col-span-4 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                  <input placeholder="HSN" value={line.hsn} onChange={(e) => setProducts((p) => p.map((r, i) => (i === idx ? { ...r, hsn: e.target.value } : r)))} className="col-span-2 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                  <input required type="number" step="0.001" min="0.001" placeholder="Qty" value={line.qty} onChange={(e) => setProducts((p) => p.map((r, i) => (i === idx ? { ...r, qty: e.target.value } : r)))} className="col-span-2 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                  <input required type="number" step="0.01" min="0.01" placeholder="Rate ₹" value={line.rate} onChange={(e) => setProducts((p) => p.map((r, i) => (i === idx ? { ...r, rate: e.target.value } : r)))} className="col-span-2 px-2.5 py-2 rounded-xl bg-input border border-input-border text-sm" />
                  <div className="col-span-1 text-right font-mono text-xs">{formatRupees(amt, false)}</div>
                  <button type="button" disabled={products.length <= 1} onClick={() => setProducts((p) => p.filter((_, i) => i !== idx))} className="col-span-1 p-1.5 text-rose-400 disabled:opacity-30">
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              );
            })}
          </div>
        </div>

        {/* Right Totals + Bank + History */}
        <div className="space-y-5">
          <div className="p-5 rounded-2xl bg-surface border border-border space-y-3">
            <h2 className="font-semibold text-sm">GST Tax & Summary</h2>
            <div className="grid grid-cols-3 gap-2">
              <div>
                <label className="block text-[11px] text-muted mb-1">CGST %</label>
                <input type="number" step="0.01" min="0" value={cgstPct} onChange={(e) => setCgstPct(e.target.value)} className="w-full px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-sm" />
              </div>
              <div>
                <label className="block text-[11px] text-muted mb-1">SGST %</label>
                <input type="number" step="0.01" min="0" value={sgstPct} onChange={(e) => setSgstPct(e.target.value)} className="w-full px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-sm" />
              </div>
              <div>
                <label className="block text-[11px] text-muted mb-1">IGST %</label>
                <input type="number" step="0.01" min="0" value={igstPct} onChange={(e) => setIgstPct(e.target.value)} className="w-full px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-sm" />
              </div>
            </div>

            <div className="space-y-1.5 pt-2 border-t border-border text-sm">
              <div className="flex justify-between"><span className="text-muted">Subtotal</span><span className="font-mono">{formatRupees(subtotalPaise)}</span></div>
              <div className="flex justify-between text-xs"><span className="text-muted">CGST</span><span className="font-mono">{formatRupees(cgstPaise)}</span></div>
              <div className="flex justify-between text-xs"><span className="text-muted">SGST</span><span className="font-mono">{formatRupees(sgstPaise)}</span></div>
              <div className="flex justify-between text-xs"><span className="text-muted">IGST</span><span className="font-mono">{formatRupees(igstPaise)}</span></div>
              <div className="flex justify-between text-base font-bold pt-2 border-t border-border">
                <span>Grand Total</span>
                <span className="font-mono text-brand">{formatRupees(grandTotalPaise)}</span>
              </div>
              <div className="text-[11px] text-muted italic pt-1">{numberToWordsIndian(grandTotalPaise)}</div>
            </div>

            <div className="space-y-2 pt-3 border-t border-border">
              <div className="text-xs font-semibold text-muted">Bank Details</div>
              <input placeholder="Bank Name" value={bankName} onChange={(e) => setBankName(e.target.value)} className="w-full px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-xs" />
              <input placeholder="Branch" value={bankBranch} onChange={(e) => setBankBranch(e.target.value)} className="w-full px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-xs" />
              <div className="grid grid-cols-2 gap-2">
                <input placeholder="Account No." value={bankAccount} onChange={(e) => setBankAccount(e.target.value)} className="px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-xs" />
                <input placeholder="IFSC" value={bankIfsc} onChange={(e) => setBankIfsc(e.target.value)} className="px-2.5 py-1.5 rounded-xl bg-input border border-input-border text-xs uppercase" />
              </div>
            </div>

            <button
              type="submit"
              disabled={generateMut.isPending}
              className="w-full py-2.5 rounded-xl bg-brand text-white font-semibold text-sm hover:opacity-90 flex items-center justify-center gap-2"
            >
              <Download className="w-4 h-4" />
              {generateMut.isPending ? "Generating PDF..." : "Save & Download Invoice PDF"}
            </button>
          </div>

          {/* Saved Invoice History */}
          <div className="p-4 rounded-2xl bg-surface border border-border space-y-2">
            <h3 className="font-semibold text-xs text-muted uppercase">Recent Saved Invoices</h3>
            {(recentInvoicesQuery.data ?? []).map((inv) => (
              <div key={inv.id} className="flex justify-between text-xs py-1.5 border-b border-border last:border-0">
                <div>
                  <div className="font-semibold">{inv.invoiceNumber}</div>
                  <div className="text-muted">{inv.customerName} • {inv.invoiceDate}</div>
                </div>
                <div className="font-mono font-semibold">{formatRupees(inv.grandTotalPaise)}</div>
              </div>
            ))}
          </div>
        </div>
      </form>
    </div>
  );
}
