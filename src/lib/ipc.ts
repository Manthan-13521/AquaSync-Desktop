/**
 * Typed Tauri invoke() wrappers and integer-precision currency/quantity helpers
 * for AquaSync Business Desktop V1.2.
 */
import { invoke } from "@tauri-apps/api/core";

let inMemoryToken: string | null = null;

export function setAuthToken(token: string | null) {
  inMemoryToken = token;
}

export function getAuthToken(): string {
  return inMemoryToken ?? "";
}

/** Parse structured AppError JSON payload serialized by Rust `ErrorPayload` if present */
export function parseIpcError(err: unknown): string {
  const raw = typeof err === "string" ? err : err instanceof Error ? err.message : String(err);
  try {
    const parsed = JSON.parse(raw);
    if (parsed && typeof parsed.message === "string") {
      return parsed.message;
    }
  } catch {
    // raw string
  }
  return raw;
}

async function authedInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>(cmd, { token: getAuthToken(), ...args });
}

// ─── Types (aligned 1:1 with src-tauri/src/models.rs) ──────────────────────

export interface AuthSessionInfo {
  token: string;
  username: string;
  mustChangePassword: boolean;
  expiresAt: string;
}

export interface AuthStatusResponse {
  authenticated: boolean;
  username?: string;
  mustChangePassword: boolean;
  dbIntegrityOk: boolean;
  dbIntegrityError?: string;
  startupWarnings: string[];
}

export interface BusinessProfile {
  businessId: string;
  name: string;
  slug: string;
  phone: string;
  address: string;
  gstNumber: string;
  invoiceDescription: string;
  cgstBps: number;
  sgstBps: number;
  igstBps: number;
  bankName: string;
  bankBranch: string;
  bankAccount: string;
  bankIfsc: string;
  theme: "light" | "dark" | "system";
  autoBackupEnabled: boolean;
  backupDir: string;
  backupRetentionDays: number;
  lastAutoBackupAt?: string;
  // V1.2 fields
  inventoryValuationMethod?: "WEIGHTED_AVG" | "FIFO";
  allowNegativeStock?: boolean;
  gstRegistrationType?: "PENDING_CONFIRMATION" | "REGULAR_ITC" | "COMPOSITION" | "UNREGISTERED";
  gstPriceMode?: "PENDING_CONFIRMATION" | "EXCLUSIVE" | "INCLUSIVE";
  financialYearStartMonth?: number;
  invoiceNextSeq?: number;
  invoicePrefix?: string;
}

export interface CustomerActivitySummary {
  date: string;
  amountPaise: number;
  firstItemName?: string;
}

export interface CustomerRecord {
  id: string;
  name: string;
  phone: string;
  businessName: string;
  gstNumber: string;
  address: string;
  totalPurchasePaise: number;
  totalPaidPaise: number;
  currentDuePaise: number;
  partyRole?: "CUSTOMER" | "SUPPLIER" | "BOTH";
  supplierTotalPurchasePaise?: number;
  supplierTotalPaidPaise?: number;
  supplierPayablePaise?: number;
  createdAt: string;
  updatedAt: string;
  lastSale?: CustomerActivitySummary;
  lastPayment?: CustomerActivitySummary;
}

export interface CustomerFinancials {
  productSentPaise: number;
  productReceivedPaise: number;
  paymentReceivedPaise: number;
  paymentGivenPaise: number;
  currentBalancePaise: number;
  salesReturnPaise?: number;
  supplierPurchasePaise?: number;
  supplierPaidPaise?: number;
  supplierReturnPaise?: number;
  supplierPayablePaise?: number;
}

export interface CustomerDetailResponse {
  customer: CustomerRecord;
  financials: CustomerFinancials;
}

export interface CustomerListFilter {
  hasDue?: boolean;
  search?: string;
  startDate?: string;
  endDate?: string;
  selector?: boolean;
  page?: number;
  limit?: number;
}

export interface PaginatedResponse<T> {
  data: T[];
  total: number;
  page: number;
  limit: number;
  totalPages: number;
}

export interface TransactionItemDto {
  name: string;
  qtyMilli: number;
  pricePaise: number;
}

export interface TransactionItemLinkInfo {
  itemId?: string;
  name: string;
  qtyMilli: number;
  pricePaise: number;
  hsnCode: string;
  discountPaise: number;
  unitCostPaise?: number;
  cogsPaise?: number;
  returnedQtyMilli: number;
}

export interface TransactionRecord {
  id: string;
  customerId: string;
  customerName: string;
  txDate: string;
  category: "SALE" | "PAYMENT" | "PURCHASE" | "SALES_RETURN" | "PURCHASE_RETURN";
  transactionType:
    | "sent"
    | "received"
    | "paid"
    | "purchase_in"
    | "purchase_out"
    | "return_in"
    | "return_out";
  amountPaise: number;
  paidAmountPaise: number;
  transportationCostPaise: number;
  paymentMethod?: "cash" | "upi" | "bank";
  notes: string;
  receiptAttachmentId?: string;
  items: TransactionItemDto[];
  createdAt: string;
  docKind?: string;
  isReversed?: boolean;
  reversalOfTxId?: string;
  linkedSaleTxId?: string;
  subtotalPaise?: number;
  discountPaise?: number;
  outwardFreightPaise?: number;
  inwardFreightPaise?: number;
  totalCogsPaise?: number;
  grossProfitPaise?: number;
  costStatus?: "COSTED" | "PARTIAL_COST" | "MISSING_COST" | "LEGACY_UNTRACKED" | "NOT_APPLICABLE";
  itemLinks?: TransactionItemLinkInfo[];
}

export interface CreateSaleInput {
  customerId: string;
  saleType: "sent" | "received";
  items: TransactionItemDto[];
  transportationCostPaise: number;
  paidAmountPaise: number;
  date?: string;
  receiptAttachmentId?: string;
  idempotencyKey: string;
}

export interface SaleItemV2Input {
  itemId?: string;
  name: string;
  qtyMilli: number;
  pricePaise: number;
  discountPaise?: number;
  hsnCode?: string;
}

export interface PostSaleV2Input {
  customerId: string;
  saleType: "sent" | "received";
  items: SaleItemV2Input[];
  outwardFreightPaise: number;
  paidAmountPaise: number;
  paymentMethod?: "cash" | "upi" | "bank";
  date?: string;
  receiptAttachmentId?: string;
  idempotencyKey: string;
  notes?: string;
  docKind?: "SALE" | "FREE_SAMPLE" | "REPAIR_OUT" | "WARRANTY_SWAP";
}

export interface PurchaseItemInputDto {
  itemId: string;
  name: string;
  qtyMilli: number;
  unitCostPaise: number;
  discountPaise?: number;
  hsnCode?: string;
}

export interface CreatePurchaseInput {
  supplierId: string;
  items: PurchaseItemInputDto[];
  inwardFreightPaise: number;
  paidAmountPaise: number;
  paymentMethod?: "cash" | "upi" | "bank";
  date?: string;
  receiptAttachmentId?: string;
  idempotencyKey: string;
  notes?: string;
}

export interface CreateSalesReturnInput {
  originalTxId: string;
  returnItems: SaleItemV2Input[];
  isDamaged: boolean;
  date?: string;
  notes?: string;
  idempotencyKey: string;
}

export interface CreatePurchaseReturnInput {
  supplierId: string;
  items: PurchaseItemInputDto[];
  originalPurchaseTxId?: string;
  date?: string;
  notes?: string;
  idempotencyKey: string;
}

export interface PaySupplierInput {
  supplierId: string;
  paymentMethod: "cash" | "upi" | "bank";
  amountPaise: number;
  date?: string;
  notes?: string;
  receiptAttachmentId?: string;
  idempotencyKey: string;
}

export interface ReverseTransactionInput {
  originalTxId: string;
  reason: string;
  date?: string;
  idempotencyKey: string;
}

export interface CreatePaymentInput {
  customerId: string;
  paymentType: "received" | "paid" | "sent";
  paymentMethod: "cash" | "upi" | "bank";
  amountPaise: number;
  date?: string;
  notes?: string;
  receiptAttachmentId?: string;
  idempotencyKey: string;
}

export interface TransactionFilter {
  customerId?: string;
  startDate?: string;
  endDate?: string;
  onlyPayments?: boolean;
  category?: string;
  page?: number;
  limit?: number;
}

export interface PaymentSummaryStats {
  totalReceiptsPaise: number;
  totalDisbursementsPaise: number;
  netCashflowPaise: number;
}

export interface PaymentsPageResponse {
  data: TransactionRecord[];
  summary: PaymentSummaryStats;
  total: number;
  page: number;
  limit: number;
  totalPages: number;
}

export interface DashboardStatsResponse {
  dailySalesPaise: number;
  monthlySalesPaise: number;
  yearlySalesPaise: number;
  totalReceivablesPaise: number;
  lowStockAlertCount: number;
  recentSales: TransactionRecord[];
  recentPayments: TransactionRecord[];
  totalCogsPaise?: number;
  grossProfitPaise?: number;
  totalStockValuePaise?: number;
  totalSupplierPayablesPaise?: number;
  monthlyExpensesPaise?: number;
  uncostedSalesCount?: number;
}

export interface TrendPoint {
  date: string;
  revenuePaise: number;
  expensesPaise: number;
  profitPaise: number;
}

export interface YearlyMonthPoint {
  month: string;
  revenuePaise: number;
  profitPaise: number;
  growthPct: number;
}

export interface ProductStatPoint {
  name: string;
  totalRevenuePaise: number;
  totalSoldMilli: number;
}

export interface MethodBreakdownPoint {
  method: string;
  totalPaise: number;
}

export interface CustomerInsightPoint {
  id: string;
  name: string;
  totalPurchasePaise: number;
  currentDuePaise: number;
}

export interface AdvancedAnalyticsResponse {
  totalRevenuePaise: number;
  totalExpensesPaise: number;
  netProfitPaise: number;
  totalReceivablesPaise: number;
  totalPayablesPaise: number;
  currentCashFlowPaise: number;
  cashInPaise: number;
  cashOutPaise: number;
  trendData: TrendPoint[];
  yearlyReport: YearlyMonthPoint[];
  topCustomers: CustomerInsightPoint[];
  highestPending: CustomerInsightPoint[];
  topProducts: ProductStatPoint[];
  leastPerformingProducts: ProductStatPoint[];
  totalPaymentsReceivedPaise: number;
  totalPaymentsGivenPaise: number;
  methodsBreakdown: MethodBreakdownPoint[];
  profitMarginPct: number;
  receivableRatioPct: number;
  cashFlowStatus: string;
  totalCogsPaise?: number;
  grossProfitPaise?: number;
  grossMarginPct?: number;
  costedRevenuePaise?: number;
  uncostedRevenuePaise?: number;
  operatingExpensesPaise?: number;
  labourAdvancesPaise?: number;
  supplierPayablesPaise?: number;
}

export interface InventoryItemRecord {
  id: string;
  name: string;
  sku: string;
  category: string;
  unit: string;
  currentStockMilli: number;
  minimumStockMilli: number;
  version: number;
  updatedAt: string;
  itemType?: string;
  hsnCode?: string;
  defaultGstBps?: number;
  defaultSellPricePaise?: number;
  avgCostPaise?: number;
  totalStockValuePaise?: number;
}

export interface InventoryKpis {
  totalProducts: number;
  healthy: number;
  nearMinimum: number;
  lowStock: number;
  outOfStock: number;
  todaysConsumptionMilli: number;
  totalStockValuePaise?: number;
  uncostedItemsCount?: number;
}

export interface InventoryPageResponse {
  items: InventoryItemRecord[];
  kpis: InventoryKpis;
  total: number;
  page: number;
  limit: number;
  totalPages: number;
}

export interface InventoryMovementRecord {
  id: string;
  txnCode: string;
  itemId: string;
  itemName: string;
  action: "STOCK_IN" | "STOCK_OUT";
  reason: string;
  quantityMilli: number;
  previousStockMilli: number;
  newStockMilli: number;
  notes: string;
  createdAt: string;
  txDate?: string;
  unitCostPaise?: number;
  valueDeltaPaise?: number;
  stockValueAfterPaise?: number;
  linkedTransactionId?: string;
}

export interface ExpenseRecord {
  id: string;
  expenseDate: string;
  expenseDateEpochMs: number;
  category: string;
  description: string;
  amountPaise: number;
  paymentMethod: string;
  vendorName: string;
  receiptAttachmentId?: string;
  notes: string;
  createdAt: string;
  updatedAt: string;
}

export interface ExpenseListResponse {
  expenses: ExpenseRecord[];
  totalCount: number;
  totalAmountPaise: number;
}

export interface LabourStaffView {
  id: string;
  name: string;
  role: string;
  salaryPaise: number;
  phone: string;
  todayStatus?: string;
  monthPresentDays: number;
  monthHalfDays: number;
  monthEarnedPaise: number;
  lifetimeEarnedPaise: number;
  totalPaidPaise: number;
  duePaise: number;
  advancePaise: number;
  monthAdvancePaise: number;
  statusLabel: string;
}

export interface LabourAdvanceEntryRecord {
  id: string;
  staffId: string;
  staffName: string;
  entryDate: string;
  yearMonth: string;
  amountPaise: number;
  paymentMethod: string;
  notes: string;
  createdAt: string;
}

export interface LabourPageSummary {
  totalStaff: number;
  presentToday: number;
  totalPaidPaise: number;
  totalAdvancePaise: number;
  totalDuePaise: number;
}

export interface LabourListResponse {
  staff: LabourStaffView[];
  summary: LabourPageSummary;
  total: number;
  page: number;
  limit: number;
  totalPages: number;
}

export interface LabourMonthSummary {
  month: string;
  year: number;
  presentDays: number;
  halfDays: number;
  earnedPaise: number;
  paidPaise: number;
  status: string;
  dueAmountPaise: number;
  advanceAmountPaise: number;
}

export interface LabourThreeMonthSummaryResponse {
  labourId: string;
  name: string;
  salaryPerDayPaise: number;
  months: LabourMonthSummary[];
}

export interface VehicleRecord {
  id: string;
  ownerName: string;
  vehicleNumber: string;
  createdAt: string;
}

export interface AttachmentInfo {
  id: string;
  sha256: string;
  originalFilename: string;
  mimeType: string;
  sizeBytes: number;
  hasThumbnail: boolean;
  status: string;
  fileExists: boolean;
  createdAt: string;
}

export interface AttachmentPreviewResponse {
  info: AttachmentInfo;
  dataUrl: string;
  isThumbnail: boolean;
}

export interface InvoiceProductLine {
  desc: string;
  hsn: string;
  qtyMilli: number;
  ratePaise: number;
}

export interface GenerateInvoiceInput {
  invoiceNumber: string;
  invoiceDate: string;
  dcNumber: string;
  orderNumber: string;
  vehicleNumber: string;
  waybillNumber: string;
  customerId?: string;
  customerName: string;
  customerBusinessName: string;
  customerAddr1: string;
  customerAddr2: string;
  customerGst: string;
  bdesc: string;
  cgstBps: number;
  sgstBps: number;
  igstBps: number;
  bankName: string;
  bankBranch: string;
  bankAccount: string;
  bankIfsc: string;
  products: InvoiceProductLine[];
}

export interface GenerateLinkedInvoiceInput {
  invoiceNumber?: string;
  saleTransactionId: string;
  dcNumber: string;
  orderNumber: string;
  vehicleNumber: string;
  waybillNumber: string;
  cgstBps: number;
  sgstBps: number;
  igstBps: number;
}

export interface InvoiceRecord {
  id: string;
  invoiceNumber: string;
  invoiceDate: string;
  customerId?: string;
  customerName: string;
  subtotalPaise: number;
  cgstPaise: number;
  sgstPaise: number;
  igstPaise: number;
  grandTotalPaise: number;
  createdAt: string;
  saleTransactionId?: string;
  stockHandledBySale?: boolean;
}

export interface ExportResult {
  filename: string;
  mimeType: string;
  sizeBytes: number;
  dataB64: string;
}

export interface BackupEntry {
  backupId: string;
  path: string;
  createdAt: string;
  dbSizeBytes: number;
  attachmentCount: number;
  manifestValid: boolean;
}

export interface DiagnosticsResponse {
  dataDir: string;
  dbPath: string;
  dbSizeBytes: number;
  walSizeBytes: number;
  attachmentCount: number;
  attachmentBytes: number;
  missingAttachments: string[];
  quarantinedFiles: number;
  dbIntegrityOk: boolean;
  foreignKeyOk: boolean;
  customerBalanceMismatches: number;
  schemaVersion: number;
  appVersion: string;
}

// ─── IPC Client ────────────────────────────────────────────────────────────

export const ipc = {
  // Auth
  healthCheck: () => invoke<string>("cmd_health_check"),
  login: (username: string, password: string) =>
    invoke<AuthSessionInfo>("cmd_login", { username, password }),
  logout: (token: string) => invoke<void>("cmd_logout", { token }),
  authStatus: (token?: string) =>
    invoke<AuthStatusResponse>("cmd_auth_status", { token: token ?? getAuthToken() }),
  changePassword: (currentPassword: string, newPassword: string) =>
    authedInvoke<void>("cmd_change_password", { currentPassword, newPassword }),

  // Business
  getBusinessProfile: () => authedInvoke<BusinessProfile>("cmd_get_business_profile"),
  updateBusinessProfile: (input: Partial<BusinessProfile>) =>
    authedInvoke<BusinessProfile>("cmd_update_business_profile", { input }),

  // Customers & Parties (V1.2 Suppliers/Dual-Role)
  listCustomers: (filter: CustomerListFilter) =>
    authedInvoke<PaginatedResponse<CustomerRecord>>("cmd_list_customers", { filter }),
  listParties: (filter: CustomerListFilter, roleFilter?: "CUSTOMER" | "SUPPLIER" | "BOTH") =>
    authedInvoke<PaginatedResponse<CustomerRecord>>("cmd_list_parties", { filter, roleFilter }),
  createCustomer: (input: {
    name: string;
    phone?: string;
    businessName?: string;
    gstNumber?: string;
    address?: string;
  }) => authedInvoke<CustomerRecord>("cmd_create_customer", { input }),
  createParty: (input: {
    name: string;
    phone?: string;
    businessName?: string;
    gstNumber?: string;
    address?: string;
    partyRole?: "CUSTOMER" | "SUPPLIER" | "BOTH";
  }) => authedInvoke<CustomerRecord>("cmd_create_party", { input }),
  updateCustomer: (input: {
    id: string;
    name: string;
    phone?: string;
    businessName?: string;
    gstNumber?: string;
    address?: string;
  }) => authedInvoke<CustomerRecord>("cmd_update_customer", { input }),
  updatePartyRole: (id: string, partyRole: "CUSTOMER" | "SUPPLIER" | "BOTH") =>
    authedInvoke<CustomerRecord>("cmd_update_party_role", { input: { id, partyRole } }),
  getCustomerDetail: (customerId: string) =>
    authedInvoke<CustomerDetailResponse>("cmd_get_customer_detail", { customerId }),

  // Ledger & V1.2 Connected Transaction Engine
  createSale: (input: CreateSaleInput) =>
    authedInvoke<TransactionRecord>("cmd_create_sale", { input }),
  postSaleV2: (input: PostSaleV2Input) =>
    authedInvoke<TransactionRecord>("cmd_post_sale_v2", { input }),
  postPurchase: (input: CreatePurchaseInput) =>
    authedInvoke<TransactionRecord>("cmd_post_purchase", { input }),
  postSalesReturn: (input: CreateSalesReturnInput) =>
    authedInvoke<TransactionRecord>("cmd_post_sales_return", { input }),
  postPurchaseReturn: (input: CreatePurchaseReturnInput) =>
    authedInvoke<TransactionRecord>("cmd_post_purchase_return", { input }),
  paySupplier: (input: PaySupplierInput) =>
    authedInvoke<TransactionRecord>("cmd_pay_supplier", { input }),
  reverseTransaction: (input: ReverseTransactionInput) =>
    authedInvoke<TransactionRecord>("cmd_reverse_transaction", { input }),
  createPayment: (input: CreatePaymentInput) =>
    authedInvoke<TransactionRecord>("cmd_create_payment", { input }),
  listTransactions: (filter: TransactionFilter) =>
    authedInvoke<PaginatedResponse<TransactionRecord>>("cmd_list_transactions", { filter }),
  listPayments: (customerId?: string, page?: number, limit?: number) =>
    authedInvoke<PaymentsPageResponse>("cmd_list_payments", { customerId, page, limit }),
  attachReceipt: (txId: string, attachmentId: string) =>
    authedInvoke<TransactionRecord>("cmd_attach_receipt", { txId, attachmentId }),

  // V1.2 Expenses
  createExpense: (input: {
    expenseDate: string;
    category: string;
    description: string;
    amountPaise: number;
    paymentMethod: string;
    vendorName?: string;
    notes?: string;
  }) => authedInvoke<ExpenseRecord>("cmd_create_expense", input),
  listExpenses: (params?: {
    category?: string;
    startDate?: string;
    endDate?: string;
    page?: number;
    limit?: number;
  }) => authedInvoke<ExpenseListResponse>("cmd_list_expenses", params ?? {}),
  deleteExpense: (id: string) => authedInvoke<void>("cmd_delete_expense", { id }),

  // Inventory
  getInventory: (search?: string, page?: number, limit?: number) =>
    authedInvoke<InventoryPageResponse>("cmd_get_inventory", { search, page, limit }),
  createInventoryItem: (input: {
    name: string;
    sku: string;
    category?: string;
    unit: string;
    minimumStockMilli: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_create_inventory_item", { input }),
  createInventoryItemV2: (input: {
    name: string;
    sku: string;
    category?: string;
    unit: string;
    minimumStockMilli: number;
    itemType?: string;
    hsnCode?: string;
    defaultGstBps?: number;
    defaultSellPricePaise?: number;
    openingStockMilli?: number;
    openingUnitCostPaise?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_create_inventory_item_v2", { input }),
  updateInventoryItem: (input: {
    id: string;
    name?: string;
    category?: string;
    unit?: string;
    minimumStockMilli?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_update_inventory_item", { input }),
  updateInventoryItemV2: (input: {
    id: string;
    name?: string;
    category?: string;
    unit?: string;
    minimumStockMilli?: number;
    itemType?: string;
    hsnCode?: string;
    defaultGstBps?: number;
    defaultSellPricePaise?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_update_inventory_item_v2", { input }),
  assignLegacyOpeningCost: (input: { itemId: string; unitCostPaise: number; date?: string }) =>
    authedInvoke<InventoryItemRecord>("cmd_assign_legacy_opening_cost", { input }),
  stockIn: (input: {
    itemId: string;
    quantityMilli: number;
    reason: string;
    notes?: string;
    expectedVersion?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_stock_in", { input }),
  stockInV2: (input: {
    itemId: string;
    quantityMilli: number;
    unitCostPaise?: number;
    reason: string;
    notes?: string;
    date?: string;
    expectedVersion?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_stock_in_v2", { input }),
  stockOut: (input: {
    itemId: string;
    quantityMilli: number;
    reason: string;
    notes?: string;
    expectedVersion?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_stock_out", { input }),
  stockOutV2: (input: {
    itemId: string;
    quantityMilli: number;
    reason: string;
    notes?: string;
    date?: string;
    expectedVersion?: number;
  }) => authedInvoke<InventoryItemRecord>("cmd_stock_out_v2", { input }),
  getMovementHistory: (itemId?: string, page?: number, limit?: number) =>
    authedInvoke<PaginatedResponse<InventoryMovementRecord>>("cmd_get_movement_history", {
      itemId,
      page,
      limit,
    }),
  archiveInventoryItem: (itemId: string) =>
    authedInvoke<void>("cmd_archive_inventory_item", { itemId }),

  // Labour & Vehicles
  getLabourList: (params: {
    search?: string;
    date?: string;
    month?: string;
    page?: number;
    limit?: number;
  }) => authedInvoke<LabourListResponse>("cmd_get_labour_list", params),
  getLabourSummary: (labourId: string) =>
    authedInvoke<LabourThreeMonthSummaryResponse>("cmd_get_labour_summary", { labourId }),
  markAttendance: (input: {
    date: string;
    records: { labourId: string; status: string }[];
  }) => authedInvoke<void>("cmd_mark_attendance", { input }),
  createLabourStaff: (input: {
    name: string;
    role: string;
    salaryPaise: number;
    phone?: string;
  }) => authedInvoke<string>("cmd_create_labour_staff", { input }),
  updateLabourStaff: (input: {
    id: string;
    name?: string;
    role?: string;
    salaryPaise?: number;
    phone?: string;
  }) => authedInvoke<void>("cmd_update_labour_staff", { input }),
  archiveLabourStaff: (labourId: string) =>
    authedInvoke<void>("cmd_archive_labour_staff", { labourId }),
  payLabour: (input: {
    labourId: string;
    amountPaise: number;
    notes?: string;
    paidAt?: string;
  }) => authedInvoke<void>("cmd_pay_labour", { input }),
  updateAdvance: (input: { labourId: string; month: string; amountPaise: number }) =>
    authedInvoke<void>("cmd_update_advance", { input }),
  addLabourAdvanceEntry: (input: {
    labourId: string;
    amountPaise: number;
    entryDate?: string;
    paymentMethod?: string;
    notes?: string;
  }) => authedInvoke<LabourAdvanceEntryRecord>("cmd_add_labour_advance_entry", { input }),
  listLabourAdvanceEntries: (labourId?: string, yearMonth?: string) =>
    authedInvoke<LabourAdvanceEntryRecord[]>("cmd_list_labour_advance_entries", {
      labourId,
      yearMonth,
    }),
  listVehicles: () => authedInvoke<VehicleRecord[]>("cmd_list_vehicles"),
  createVehicle: (input: { ownerName: string; vehicleNumber: string }) =>
    authedInvoke<VehicleRecord>("cmd_create_vehicle", { input }),
  deleteVehicle: (vehicleId: string) =>
    authedInvoke<void>("cmd_delete_vehicle", { vehicleId }),

  // Analytics
  getDashboardStats: () => authedInvoke<DashboardStatsResponse>("cmd_get_dashboard_stats"),
  getAdvancedAnalytics: (timeframe?: string) =>
    authedInvoke<AdvancedAnalyticsResponse>("cmd_get_advanced_analytics", { timeframe }),

  // Attachments
  storeAttachmentBase64: (filename: string, base64Data: string) =>
    authedInvoke<AttachmentInfo>("cmd_store_attachment_base64", { filename, base64Data }),
  getAttachmentPreview: (attachmentId: string, preferThumbnail?: boolean) =>
    authedInvoke<AttachmentPreviewResponse>("cmd_get_attachment_preview", {
      attachmentId,
      preferThumbnail,
    }),
  resolveAttachmentPath: (attachmentId: string) =>
    authedInvoke<string>("cmd_resolve_attachment_path", { attachmentId }),

  // Backup & Diagnostics
  createBackup: (customDir?: string, label?: string) =>
    authedInvoke<BackupEntry>("cmd_create_backup", { customDir, label }),
  listBackups: (customDir?: string) =>
    authedInvoke<BackupEntry[]>("cmd_list_backups", { customDir }),
  restoreBackup: (backupPath: string) =>
    invoke<string>("cmd_validate_and_restore_backup", {
      token: getAuthToken() || undefined,
      backupPath,
    }),
  getDiagnostics: () => authedInvoke<DiagnosticsResponse>("cmd_get_diagnostics"),

  // Exports & Invoices
  generateInvoicePdf: (input: GenerateInvoiceInput) =>
    authedInvoke<[ExportResult, InvoiceRecord]>("cmd_generate_invoice_pdf", { input }),
  generateLinkedInvoicePdf: (input: GenerateLinkedInvoiceInput) =>
    authedInvoke<[ExportResult, InvoiceRecord]>("cmd_generate_linked_invoice_pdf", { input }),
  getNextInvoiceNumber: () => authedInvoke<string>("cmd_get_next_invoice_number"),
  listInvoices: (limit?: number) => authedInvoke<InvoiceRecord[]>("cmd_list_invoices", { limit }),
  exportCustomersXlsx: (filter: CustomerListFilter) =>
    authedInvoke<ExportResult>("cmd_export_customers_xlsx", { filter }),
  exportCustomersPdf: (filter: CustomerListFilter) =>
    authedInvoke<ExportResult>("cmd_export_customers_pdf", { filter }),
  exportTransactionsXlsx: (filter: TransactionFilter) =>
    authedInvoke<ExportResult>("cmd_export_transactions_xlsx", { filter }),
  exportTransactionsPdf: (filter: TransactionFilter) =>
    authedInvoke<ExportResult>("cmd_export_transactions_pdf", { filter }),
  exportFullJson: () => authedInvoke<ExportResult>("cmd_export_full_json"),

  // V1.1 / V1.2 Proposals, Owner Approvals, Audit, Agent Sessions & Shortcuts
  listProposalBatches: (params?: { status?: string; page?: number; limit?: number }) =>
    authedInvoke<PaginatedResponse<ProposalBatchSummary>>("cmd_list_proposal_batches", params ?? {}),
  getProposalBatch: (batchId: string) =>
    authedInvoke<ProposalBatchDetail>("cmd_get_proposal_batch", { batchId }),
  verifyOrEditProposalItem: (input: {
    batchId: string;
    itemId: string;
    updatedOperation?: Record<string, unknown>;
    markVerified: boolean;
  }) => authedInvoke<ProposalBatchDetail>("cmd_verify_or_edit_proposal_item", input),
  approveProposalBatch: (batchId: string, itemIds?: string[]) =>
    authedInvoke<ProposalApprovalRecord>("cmd_approve_proposal_batch", { batchId, itemIds }),
  applyProposalBatch: (batchId: string, approvalId?: string) =>
    authedInvoke<ProposalReceipt>("cmd_apply_proposal_batch", { batchId, approvalId }),
  approveAndApplyProposalBatch: (batchId: string, itemIds?: string[]) =>
    authedInvoke<ProposalReceipt>("cmd_approve_and_apply_proposal_batch", { batchId, itemIds }),
  rejectProposal: (batchId: string, itemId?: string, reason?: string) =>
    authedInvoke<ProposalBatchDetail>("cmd_reject_proposal", { batchId, itemId, reason }),
  listAiAuditEvents: (params?: { batchId?: string; page?: number; limit?: number }) =>
    authedInvoke<PaginatedResponse<AiAuditEventRecord>>("cmd_list_ai_audit_events", params ?? {}),
  listAgentSessions: () => authedInvoke<AgentSessionView[]>("cmd_list_agent_sessions"),
  revokeAllAgentSessions: () => authedInvoke<number>("cmd_revoke_all_agent_sessions"),
  getShortcuts: () => authedInvoke<ShortcutBinding[]>("cmd_get_shortcuts"),
  saveShortcuts: (updates: { actionId: string; keys: string }[]) =>
    authedInvoke<ShortcutBinding[]>("cmd_save_shortcuts", { updates }),
  resetShortcuts: () => authedInvoke<ShortcutBinding[]>("cmd_reset_shortcuts"),
  getDbInstanceInfo: () => authedInvoke<DbInstanceInfo>("cmd_get_db_instance_info"),
} as const;

// ─── V1.1 Types ────────────────────────────────────────────────────────────

export interface UncertainField {
  field: string;
  extractedText: string;
  alternatives: string[];
  reason: string;
}

export interface SourceDocumentMeta {
  sourcePath?: string;
  documentType?: string;
  extractedText?: string;
  sha256?: string;
  notes?: string;
}

export interface ProposalItemRecord {
  id: string;
  batchId: string;
  itemIndex: number;
  operationType: string;
  targetEntityType?: string;
  targetEntityId?: string;
  payloadJson: Record<string, unknown>;
  uncertainFields: UncertainField[];
  verifiedByOwner: boolean;
  rowStatus: "PENDING" | "BLOCKED_VERIFICATION" | "APPROVED" | "REJECTED" | "APPLIED" | "FAILED" | "SKIPPED";
  warnings: string[];
  preview: Record<string, unknown>;
  rowSha256: string;
  resultEntityId?: string;
  resultJson?: Record<string, unknown>;
  errorMessage?: string;
  updatedAt: string;
}

export interface ProposalApprovalRecord {
  id: string;
  batchId: string;
  approvedItemIds: string[];
  boundContentSha256: string;
  boundDbInstanceId: string;
  approvedByAccountId: string;
  approvedAt: string;
  expiresAt: string;
  consumedAt?: string;
  revokedAt?: string;
}

export interface ProposalBatchDetail {
  id: string;
  dbInstanceId: string;
  title: string;
  agentSource: string;
  status: string;
  contentSha256: string;
  preconditions: Record<string, unknown>;
  summary: Record<string, unknown>;
  sourceDocument?: SourceDocumentMeta;
  idempotencyKey?: string;
  expiresAt: string;
  createdAt: string;
  updatedAt: string;
  items: ProposalItemRecord[];
  approvals: ProposalApprovalRecord[];
}

export interface ProposalBatchSummary {
  id: string;
  dbInstanceId: string;
  title: string;
  agentSource: string;
  status: string;
  contentSha256: string;
  itemCount: number;
  pendingVerificationCount: number;
  approvedCount: number;
  appliedCount: number;
  summary: Record<string, unknown>;
  expiresAt: string;
  createdAt: string;
  updatedAt: string;
}

export interface ProposalReceipt {
  batchId: string;
  approvalId: string;
  dbInstanceId: string;
  executedAt: string;
  appliedItemIds: string[];
  createdEntityIds: string[];
  balanceMismatches: number;
  status: string;
  items: ProposalItemRecord[];
}

export interface AiAuditEventRecord {
  id: number;
  batchId?: string;
  proposalItemId?: string;
  approvalId?: string;
  agentSource: string;
  eventType: string;
  operationType?: string;
  affectedEntityType?: string;
  affectedEntityId?: string;
  beforeJson?: Record<string, unknown>;
  afterJson?: Record<string, unknown>;
  proposalSnapshotSha256?: string;
  attachmentRefs: Record<string, unknown>[];
  reversalOfId?: string;
  status: string;
  reason: string;
  approvedAt?: string;
  executedAt?: string;
  createdAt: string;
}

export interface AgentSessionView {
  tokenPrefix: string;
  agentSource: string;
  scope: string;
  createdAt: string;
  expiresAt: string;
  lastSeenAt: string;
}

export interface ShortcutBinding {
  actionId: string;
  label: string;
  category: string;
  keys: string;
  defaultKeys: string;
}

export interface DbInstanceInfo {
  dbInstanceId: string;
  appVersion: string;
}

// ─── Precision Formatting & Parsing Helpers ────────────────────────────────

/** Format paise as Indian rupee string: ₹1,23,456.78 */
export function formatRupees(paise: number, showZeroDecimals = true): string {
  const safe = Number.isFinite(paise) ? Math.round(paise) : 0;
  const abs = Math.abs(safe);
  const sign = safe < 0 ? "-" : "";
  const rupees = Math.floor(abs / 100);
  const p = abs % 100;
  const rupeesStr = rupees.toLocaleString("en-IN");
  if (!showZeroDecimals && p === 0) return `${sign}₹${rupeesStr}`;
  return `${sign}₹${rupeesStr}.${String(p).padStart(2, "0")}`;
}

/** Parse rupee string or number into integer paise (rounds half-up at 2 decimals) */
export function rupeesToPaise(val: string | number): number {
  const num = typeof val === "number" ? val : parseFloat(String(val).trim());
  if (!Number.isFinite(num) || num < 0) return 0;
  return Math.round(num * 100);
}

export function paiseToRupeesInput(paise: number): string {
  return (paise / 100).toFixed(2).replace(/\.00$/, "");
}

/** Parse unit quantity string into milli-units (1.5 -> 1500) */
export function parseQtyMilli(val: string | number): number {
  const num = typeof val === "number" ? val : parseFloat(String(val).trim());
  if (!Number.isFinite(num) || num < 0) return 0;
  return Math.round(num * 1000);
}

/** Format milli-units dropping trailing zeros (1500 -> "1.5") */
export function formatMilli(milli: number): string {
  const val = milli / 1000;
  if (Number.isInteger(val)) return String(val);
  return val.toFixed(3).replace(/\.?0+$/, "");
}

/** Exact integer line subtotal in paise (mirrors Rust calc_line_amount_paise) */
export function calcLineAmountPaise(qtyMilli: number, pricePaise: number): number {
  if (qtyMilli <= 0 || pricePaise <= 0) return 0;
  return Math.floor((qtyMilli * pricePaise + 500) / 1000);
}

/** Exact tax calculation in paise (mirrors Rust calc_tax_paise) */
export function calcTaxPaise(subtotalPaise: number, rateBps: number): number {
  if (subtotalPaise <= 0 || rateBps <= 0) return 0;
  return Math.floor((subtotalPaise * rateBps + 5000) / 10000);
}

/** Indian Number-to-Words converter matching Rust `number_to_words_indian` */
export function numberToWordsIndian(paiseTotal: number): string {
  if (!Number.isFinite(paiseTotal) || paiseTotal <= 0) return "ZERO RUPEES ONLY";
  const rounded = Math.round(paiseTotal);
  const rupees = Math.floor(rounded / 100);
  const paise = rounded % 100;

  const ones = [
    "", "ONE", "TWO", "THREE", "FOUR", "FIVE", "SIX", "SEVEN", "EIGHT", "NINE", "TEN",
    "ELEVEN", "TWELVE", "THIRTEEN", "FOURTEEN", "FIFTEEN", "SIXTEEN", "SEVENTEEN",
    "EIGHTEEN", "NINETEEN",
  ];
  const tens = ["", "", "TWENTY", "THIRTY", "FORTY", "FIFTY", "SIXTY", "SEVENTY", "EIGHTY", "NINETY"];

  const convert = (num: number): string => {
    if (num === 0) return "";
    if (num < 20) return ones[num];
    if (num < 100) {
      const r = num % 10;
      return r > 0 ? `${tens[Math.floor(num / 10)]} ${ones[r]}` : tens[Math.floor(num / 10)];
    }
    if (num < 1000) {
      const r = num % 100;
      return r > 0 ? `${ones[Math.floor(num / 100)]} HUNDRED AND ${convert(r)}` : `${ones[Math.floor(num / 100)]} HUNDRED`;
    }
    if (num < 100_000) {
      const r = num % 1000;
      return r > 0 ? `${convert(Math.floor(num / 1000))} THOUSAND ${convert(r)}` : `${convert(Math.floor(num / 1000))} THOUSAND`;
    }
    if (num < 10_000_000) {
      const r = num % 100_000;
      return r > 0 ? `${convert(Math.floor(num / 100_000))} LAKH ${convert(r)}` : `${convert(Math.floor(num / 100_000))} LAKH`;
    }
    const r = num % 10_000_000;
    return r > 0
      ? `${convert(Math.floor(num / 10_000_000))} CRORE ${convert(r)}`
      : `${convert(Math.floor(num / 10_000_000))} CRORE`;
  };

  let out = rupees > 0 ? `${convert(rupees)} RUPEES` : "ZERO RUPEES";
  if (paise > 0) out += ` AND ${convert(paise)} PAISE`;
  return `${out} ONLY`;
}

export function generateIdempotencyKey(): string {
  return `idemp_${Date.now()}_${Math.random().toString(36).slice(2, 10)}`;
}

export function downloadExportResult(result: ExportResult) {
  const bytes = Uint8Array.from(atob(result.dataB64), (c) => c.charCodeAt(0));
  const blob = new Blob([bytes], { type: result.mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = result.filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function fileToBase64(file: File): Promise<string> {
  const buffer = await file.arrayBuffer();
  const bytes = new Uint8Array(buffer);
  let binary = "";
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary);
}

export function todayIST(): string {
  return new Date().toLocaleDateString("sv-SE", { timeZone: "Asia/Kolkata" });
}

export function currentMonthIST(): string {
  return todayIST().slice(0, 7);
}
