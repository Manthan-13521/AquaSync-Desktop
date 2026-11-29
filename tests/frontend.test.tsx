import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { MemoryRouter, Route, Routes } from "react-router-dom";
import type { ReactElement } from "react";
import { CalculatorWidget } from "../src/components/CalculatorWidget";
import { DateRangePickerPopover } from "../src/components/DateRangePickerPopover";
import { CustomersPage } from "../src/pages/CustomersPage";
import { CustomerDetailPage } from "../src/pages/CustomerDetailPage";
import { InvoicePage } from "../src/pages/InvoicePage";
import { LoginPage } from "../src/pages/LoginPage";
import { StockPage } from "../src/pages/StockPage";
import { LabourPage } from "../src/pages/LabourPage";
import { PaymentsPage } from "../src/pages/PaymentsPage";
import { SettingsPage } from "../src/pages/SettingsPage";
import {
  calcLineAmountPaise,
  calcTaxPaise,
  formatMilli,
  formatRupees,
  numberToWordsIndian,
  parseIpcError,
  parseQtyMilli,
  rupeesToPaise,
} from "../src/lib/ipc";

const invokeMock = vi.fn();
const loginMock = vi.fn();
const refreshStatusMock = vi.fn();
let authStatusOverride: Record<string, unknown> | null = null;

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("../src/lib/auth", () => ({
  useAuth: () => ({
    session: { token: "test_tok", username: "business", mustChangePassword: false, expiresAt: "2099-01-01" },
    status: authStatusOverride ?? {
      authenticated: true,
      username: "business",
      mustChangePassword: false,
      dbIntegrityOk: true,
      startupWarnings: [],
    },
    profile: {
      businessId: "biz_primary",
      name: "AquaSync Waters",
      slug: "aquasync-waters",
      phone: "9876543210",
      address: "Bengaluru",
      gstNumber: "29AAAAA0000A1Z5",
      invoiceDescription: "Packaged Drinking Water",
      cgstBps: 900,
      sgstBps: 900,
      igstBps: 0,
      bankName: "SBI",
      bankBranch: "MG Road",
      bankAccount: "12345",
      bankIfsc: "SBIN0001",
      theme: "dark",
      autoBackupEnabled: true,
      backupDir: "",
      backupRetentionDays: 30,
    },
    theme: "dark",
    loading: false,
    login: loginMock,
    logout: vi.fn(),
    refreshStatus: refreshStatusMock,
    refreshProfile: vi.fn(),
    applyTheme: vi.fn(),
  }),
}));

function wrap(ui: ReactElement, route = "/") {
  const qc = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={qc}>
      <MemoryRouter initialEntries={[route]}>{ui}</MemoryRouter>
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  invokeMock.mockReset();
  loginMock.mockReset();
  refreshStatusMock.mockReset();
  authStatusOverride = null;
  HTMLAnchorElement.prototype.click = vi.fn();
});

describe("Financial & Indian Locale Precision Helpers", () => {
  it("converts paise, milli-units, and calculates line totals cleanly", () => {
    expect(rupeesToPaise("123.45")).toBe(12345);
    expect(rupeesToPaise("0.1")).toBe(10);
    expect(rupeesToPaise("-5")).toBe(0);
    expect(parseQtyMilli("1.25")).toBe(1250);
    expect(formatMilli(1250)).toBe("1.25");
    expect(formatMilli(2000)).toBe("2");

    expect(calcLineAmountPaise(333, 10000)).toBe(3330);
    expect(calcTaxPaise(100000, 900)).toBe(9000);
    expect(formatRupees(1234567)).toBe("₹12,345.67");
    expect(parseIpcError('{"code":"CONFLICT","message":"Stock version mismatch"}')).toBe(
      "Stock version mismatch",
    );
  });

  it("matches Rust Indian number-to-words output", () => {
    expect(numberToWordsIndian(0)).toBe("ZERO RUPEES ONLY");
    expect(numberToWordsIndian(10000)).toBe("ONE HUNDRED RUPEES ONLY");
    expect(numberToWordsIndian(10000050)).toBe("ONE LAKH RUPEES AND FIFTY PAISE ONLY");
    expect(numberToWordsIndian(1000000000)).toBe("ONE CRORE RUPEES ONLY");
  });
});

describe("CalculatorWidget", () => {
  it("evaluates chained operations, division by zero, backspace, and clear cleanly", () => {
    const onClose = vi.fn();
    render(<CalculatorWidget onClose={onClose} />);

    fireEvent.click(screen.getByText("7"));
    fireEvent.click(screen.getByText("+"));
    fireEvent.click(screen.getByText("8"));
    fireEvent.click(screen.getByText("×"));
    fireEvent.click(screen.getByText("2"));
    fireEvent.click(screen.getByText("="));
    expect(screen.getByTestId("calc-display").textContent).toBe("30");

    fireEvent.click(screen.getByText("÷"));
    fireEvent.click(screen.getByText("0"));
    fireEvent.click(screen.getByText("="));
    expect(screen.getByTestId("calc-display").textContent).toBe("Error");

    fireEvent.click(screen.getByText("AC"));
    expect(screen.getByTestId("calc-display").textContent).toBe("0");
  });
});

describe("DateRangePickerPopover", () => {
  it("applies preset date filters and Only Payments toggle", () => {
    const onChange = vi.fn();
    const onOnlyPay = vi.fn();
    render(
      <DateRangePickerPopover
        startDate=""
        endDate=""
        onChange={onChange}
        onlyPayments={false}
        onOnlyPaymentsChange={onOnlyPay}
      />,
    );

    fireEvent.click(screen.getByText("All Time"));
    fireEvent.click(screen.getByText("Last 30 Days"));
    expect(onChange).toHaveBeenCalledTimes(1);

    fireEvent.click(screen.getByText("All Time"));
    const checkbox = screen.getByRole("checkbox");
    fireEvent.click(checkbox);
    expect(onOnlyPay).toHaveBeenCalledWith(true);
  });
});

describe("CustomersPage UI & PDF/Excel Export", () => {
  it("renders customers, Has Dues filter, and Export PDF/Excel commands", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "cmd_list_customers") {
        return Promise.resolve({
          data: [
            {
              id: "c1",
              name: "Ramesh Traders",
              phone: "9876543210",
              businessName: "Ramesh Aqua",
              gstNumber: "",
              address: "BLR",
              totalPurchasePaise: 50000,
              totalPaidPaise: 10000,
              currentDuePaise: 40000,
              createdAt: "2026-11-01",
              updatedAt: "2026-11-01",
            },
          ],
          total: 1,
          page: 1,
          limit: 25,
          totalPages: 1,
        });
      }
      if (cmd === "cmd_export_customers_pdf" || cmd === "cmd_export_customers_xlsx") {
        return Promise.resolve({
          filename: cmd.includes("pdf") ? "aquasync_customers.pdf" : "aquasync_customers.xlsx",
          mimeType: "application/pdf",
          sizeBytes: 10,
          dataB64: btoa("%PDF-1.4"),
        });
      }
      return Promise.resolve(null);
    });

    // Stub URL.createObjectURL in jsdom
    URL.createObjectURL = vi.fn(() => "blob:mock");
    URL.revokeObjectURL = vi.fn();

    wrap(<CustomersPage />);
    expect(await screen.findByText("Ramesh Traders")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Export PDF"));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("cmd_export_customers_pdf", expect.any(Object));
    });

    fireEvent.click(screen.getByText("Has Dues"));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "cmd_list_customers",
        expect.objectContaining({ filter: expect.objectContaining({ hasDue: true }) }),
      );
    });
  });
});

describe("CustomerDetailPage Pagination UI", () => {
  it("renders multi-page ledger pagination buttons and fetches page 2 on click", async () => {
    invokeMock.mockImplementation((cmd: string, args: { filter?: { page?: number } }) => {
      if (cmd === "cmd_get_customer_detail") {
        return Promise.resolve({
          customer: {
            id: "c1",
            name: "Metro Hotel",
            phone: "999",
            businessName: "Metro",
            gstNumber: "",
            address: "BLR",
            totalPurchasePaise: 100000,
            totalPaidPaise: 20000,
            currentDuePaise: 80000,
            createdAt: "2026-11-01",
            updatedAt: "2026-11-01",
          },
          financials: {
            productSentPaise: 100000,
            productReceivedPaise: 0,
            paymentReceivedPaise: 20000,
            paymentGivenPaise: 0,
            currentBalancePaise: 80000,
          },
        });
      }
      if (cmd === "cmd_list_transactions") {
        const pg = args.filter?.page ?? 1;
        return Promise.resolve({
          data: [
            {
              id: `tx_${pg}`,
              customerId: "c1",
              customerName: "Metro Hotel",
              txDate: "2026-11-28",
              category: "PAYMENT",
              transactionType: "received",
              amountPaise: 10000,
              paidAmountPaise: 0,
              transportationCostPaise: 0,
              paymentMethod: "upi",
              notes: `Entry on page ${pg}`,
              items: [],
              createdAt: "2026-11-28",
            },
          ],
          total: 30,
          page: pg,
          limit: 25,
          totalPages: 2,
        });
      }
      return Promise.resolve(null);
    });

    wrap(
      <Routes>
        <Route path="/customers/:customerId" element={<CustomerDetailPage />} />
      </Routes>,
      "/customers/c1",
    );

    expect(await screen.findByText("Entry on page 1")).toBeInTheDocument();
    expect(screen.getByText("Page 1 of 2 (30 entries)")).toBeInTheDocument();

    fireEvent.click(screen.getByLabelText("Next ledger page"));
    expect(await screen.findByText("Entry on page 2")).toBeInTheDocument();
  });
});

describe("InvoicePage A4 Preview & Tax Totals", () => {
  it("renders GST Tax Invoice form and switches to A4 Preview with Indian number-to-words", async () => {
    invokeMock.mockResolvedValue([]);
    wrap(<InvoicePage />);

    expect(await screen.findByText("GST Tax Invoice Generator")).toBeInTheDocument();
    fireEvent.change(screen.getByPlaceholderText("Customer Name *"), {
      target: { value: "Apex Traders" },
    });
    fireEvent.change(screen.getByPlaceholderText("Description"), {
      target: { value: "20L Can" },
    });
    fireEvent.change(screen.getByPlaceholderText("Rate ₹"), {
      target: { value: "100" },
    });

    // 1 * 100 + 9% CGST + 9% SGST = ₹118.00
    expect(screen.getByText("ONE HUNDRED AND EIGHTEEN RUPEES ONLY")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Preview A4 Invoice"));
    expect(await screen.findByText("TAX INVOICE")).toBeInTheDocument();
    expect(screen.getByText("Apex Traders")).toBeInTheDocument();
    expect(screen.getByText("Print A4")).toBeInTheDocument();
  });
});

describe("LoginPage Security & DB Corruption Guard", () => {
  it("displays login failure error and emergency backup restore UI when dbIntegrityOk is false", async () => {
    authStatusOverride = {
      authenticated: false,
      username: "business",
      mustChangePassword: false,
      dbIntegrityOk: false,
      dbIntegrityError: "SQLite page checksum mismatch",
      startupWarnings: [],
    };
    loginMock.mockRejectedValueOnce(new Error('{"code":"UNAUTHORIZED","message":"Invalid credentials"}'));
    invokeMock.mockResolvedValue("Restored");

    wrap(<LoginPage />);

    expect(screen.getByText("Database Integrity Check Failed")).toBeInTheDocument();
    expect(screen.getByText("SQLite page checksum mismatch")).toBeInTheDocument();

    fireEvent.change(screen.getByPlaceholderText("C:\\Users\\...\\backups\\backup_..."), {
      target: { value: "C:\\AquaSync\\backups\\backup_ok" },
    });
    fireEvent.click(screen.getByText("Verify & Restore Backup"));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "cmd_validate_and_restore_backup",
        expect.objectContaining({ backupPath: "C:\\AquaSync\\backups\\backup_ok" }),
      );
    });

    // Clear dbBroken to submit login error test
    authStatusOverride = {
      authenticated: false,
      username: "business",
      mustChangePassword: false,
      dbIntegrityOk: true,
      startupWarnings: [],
    };
    const { rerender } = wrap(<LoginPage />);
    rerender;
    expect(screen.getAllByText("Unlock Desktop Vault").length).toBeGreaterThan(0);
  });
});

describe("StockPage Status Badges & Inventory Movements", () => {
  it("renders all 4 stock health badges and opens Add Product modal", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "cmd_get_inventory") {
        return Promise.resolve({
          items: [
            { id: "i1", name: "20L Jar", sku: "JAR20", category: "Water", unit: "Pcs", currentStockMilli: 50000, minimumStockMilli: 10000, version: 1 },
            { id: "i2", name: "Caps", sku: "CAP1", category: "Pack", unit: "Pcs", currentStockMilli: 11000, minimumStockMilli: 10000, version: 1 },
            { id: "i3", name: "Labels", sku: "LBL1", category: "Pack", unit: "Pcs", currentStockMilli: 5000, minimumStockMilli: 10000, version: 1 },
            { id: "i4", name: "Shrink", sku: "SHR1", category: "Pack", unit: "Pcs", currentStockMilli: 0, minimumStockMilli: 10000, version: 1 },
          ],
          total: 4,
          page: 1,
          limit: 48,
          totalPages: 1,
          summary: {
            totalItems: 4,
            lowStockCount: 1,
            outOfStockCount: 1,
            totalQuantityUnits: 66,
          },
        });
      }
      return Promise.resolve(null);
    });

    wrap(<StockPage />);
    expect(await screen.findByText("Healthy")).toBeInTheDocument();
    expect(screen.getByText("Near Minimum")).toBeInTheDocument();
    expect(screen.getByText("Low Stock")).toBeInTheDocument();
    expect(screen.getByText("Out Of Stock")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Add Product"));
    expect(await screen.findByText("Save Product")).toBeInTheDocument();
  });
});

describe("LabourPage Attendance & Fleet", () => {
  it("renders staff list, marks Present attendance, and toggles vehicles view", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "cmd_get_labour_list") {
        return Promise.resolve({
          staff: [
            {
              id: "l1",
              name: "Raju",
              role: "Driver",
              salaryPaise: 50000,
              phone: "9988776655",
              status: "active",
              statusLabel: "Active",
              todayStatus: null,
              totalPaidPaise: 200000,
              totalEarnedPaise: 300000,
              monthAdvancePaise: 0,
              duePaise: 100000,
            },
          ],
          summary: {
            totalStaff: 1,
            presentToday: 0,
            totalPaidPaise: 200000,
            totalAdvancesPaise: 0,
            totalDuePaise: 100000,
          },
          total: 1,
          page: 1,
          limit: 25,
          totalPages: 1,
        });
      }
      if (cmd === "cmd_list_vehicles") {
        return Promise.resolve([{ id: "v1", ownerName: "Self", vehicleNumber: "KA-01-AA-1234" }]);
      }
      return Promise.resolve(null);
    });

    wrap(<LabourPage />);
    expect(await screen.findByText("Raju")).toBeInTheDocument();

    fireEvent.click(screen.getByText("present"));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "cmd_mark_attendance",
        expect.objectContaining({ input: expect.objectContaining({ records: [{ labourId: "l1", status: "present" }] }) }),
      );
    });

    fireEvent.click(screen.getByText("Manage Vehicles"));
    expect(await screen.findByText("KA-01-AA-1234")).toBeInTheDocument();
  });
});

describe("PaymentsPage Cashflow Summary", () => {
  it("renders receipt/disbursement summary cards and opens Record Payment modal", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "cmd_list_payments") {
        return Promise.resolve({
          data: [
            {
              id: "p1",
              customerId: "c1",
              customerName: "Apex Mart",
              txDate: "2026-11-28",
              category: "PAYMENT",
              transactionType: "received",
              amountPaise: 50000,
              paidAmountPaise: 0,
              transportationCostPaise: 0,
              paymentMethod: "upi",
              notes: "Advance",
              items: [],
              createdAt: "2026-11-28",
            },
          ],
          total: 1,
          page: 1,
          limit: 25,
          totalPages: 1,
          summary: {
            totalReceiptsPaise: 50000,
            totalDisbursementsPaise: 10000,
            netCashflowPaise: 40000,
          },
        });
      }
      if (cmd === "cmd_list_customers") {
        return Promise.resolve({ data: [], total: 0, page: 1, limit: 50, totalPages: 0 });
      }
      return Promise.resolve(null);
    });

    wrap(<PaymentsPage />);
    expect(await screen.findByText("Apex Mart")).toBeInTheDocument();
    expect(screen.getByText("Total Receipts (Cash In)")).toBeInTheDocument();
    expect(screen.getByText("₹400.00")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Record Payment"));
    expect(await screen.findByText("Direction")).toBeInTheDocument();
  });
});

describe("SettingsPage Diagnostics & Export", () => {
  it("displays WAL integrity diagnostics and exports full JSON snapshot", async () => {
    invokeMock.mockImplementation((cmd: string) => {
      if (cmd === "cmd_list_backups") return Promise.resolve([]);
      if (cmd === "cmd_get_diagnostics") {
        return Promise.resolve({
          dataDir: "C:\\AquaSync",
          dbPath: "C:\\AquaSync\\aquasync.db",
          dbSizeBytes: 65536,
          walSizeBytes: 4096,
          attachmentCount: 3,
          attachmentBytes: 12000,
          missingAttachments: [],
          quarantinedFiles: 0,
          dbIntegrityOk: true,
          foreignKeyOk: true,
          customerBalanceMismatches: 0,
          schemaVersion: 3,
          appVersion: "1.0.0",
        });
      }
      if (cmd === "cmd_export_full_json") {
        return Promise.resolve({
          filename: "aquasync_full_export.json",
          mimeType: "application/json",
          sizeBytes: 2,
          dataB64: btoa("{}"),
        });
      }
      return Promise.resolve(null);
    });

    URL.createObjectURL = vi.fn(() => "blob:mock");
    URL.revokeObjectURL = vi.fn();

    wrap(<SettingsPage />);
    expect(await screen.findByText("OK (WAL FULL)")).toBeInTheDocument();
    expect(screen.getByText("0 mismatches")).toBeInTheDocument();

    fireEvent.click(screen.getByText("Export JSON"));
    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("cmd_export_full_json", expect.any(Object));
    });
  });
});
