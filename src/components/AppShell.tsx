import { useState, type ReactNode } from "react";
import { NavLink } from "react-router-dom";
import {
  LayoutDashboard,
  Users,
  ShoppingCart,
  CreditCard,
  HardHat,
  Package,
  BarChart3,
  FileText,
  Settings,
  Calculator,
  Sun,
  Moon,
  LogOut,
  AlertTriangle,
  ChevronLeft,
  ChevronRight,
  Droplets,
} from "lucide-react";
import { useAuth } from "../lib/auth";
import { CalculatorWidget } from "./CalculatorWidget";

const NAV_ITEMS = [
  { to: "/dashboard", label: "Dashboard", icon: LayoutDashboard },
  { to: "/customers", label: "Customers", icon: Users },
  { to: "/sales", label: "Sales", icon: ShoppingCart },
  { to: "/payments", label: "Payments", icon: CreditCard },
  { to: "/labour", label: "Labour", icon: HardHat },
  { to: "/stock", label: "Stock", icon: Package },
  { to: "/analytics", label: "Analytics", icon: BarChart3 },
  { to: "/invoice", label: "Invoice", icon: FileText },
  { to: "/settings", label: "Settings", icon: Settings },
];

export function AppShell({ children }: { children: ReactNode }) {
  const { status, profile, theme, applyTheme, logout } = useAuth();
  const [collapsed, setCollapsed] = useState(false);
  const [showCalc, setShowCalc] = useState(false);

  const toggleTheme = () => {
    const next = theme === "dark" ? "light" : "dark";
    void applyTheme(next, true);
  };

  return (
    <div className="min-h-screen flex bg-background text-foreground">
      {/* Sidebar */}
      <aside
        className={`${
          collapsed ? "w-18" : "w-60"
        } shrink-0 border-r border-sidebar-border bg-sidebar flex flex-col transition-all duration-200`}
      >
        <div className="h-14 px-4 flex items-center justify-between border-b border-sidebar-border">
          {!collapsed && (
            <div className="flex items-center gap-2 min-w-0">
              <div className="p-1.5 rounded-xl bg-brand/15 text-brand shrink-0">
                <Droplets className="w-5 h-5" />
              </div>
              <div className="truncate">
                <div className="font-bold text-sm truncate">{profile?.name || "AquaSync"}</div>
                <div className="text-[10px] text-muted uppercase tracking-wider">Business Desktop</div>
              </div>
            </div>
          )}
          <button
            onClick={() => setCollapsed((c) => !c)}
            aria-label="Toggle sidebar"
            className="p-1.5 rounded-lg text-muted hover:text-foreground hover:bg-surface-hover"
          >
            {collapsed ? <ChevronRight className="w-4 h-4" /> : <ChevronLeft className="w-4 h-4" />}
          </button>
        </div>

        <nav className="flex-1 p-2.5 space-y-1 overflow-y-auto custom-scrollbar">
          {NAV_ITEMS.map(({ to, label, icon: Icon }) => (
            <NavLink
              key={to}
              to={to}
              className={({ isActive }) =>
                `flex items-center gap-3 px-3 py-2.5 rounded-xl text-sm font-medium transition-colors ${
                  isActive
                    ? "bg-sidebar-accent text-brand"
                    : "text-muted hover:text-foreground hover:bg-surface-hover"
                }`
              }
            >
              <Icon className="w-4 h-4 shrink-0" />
              {!collapsed && <span className="truncate">{label}</span>}
            </NavLink>
          ))}
        </nav>

        <div className="p-2.5 border-t border-sidebar-border space-y-1">
          <button
            onClick={toggleTheme}
            className="w-full flex items-center gap-3 px-3 py-2 rounded-xl text-sm text-muted hover:text-foreground hover:bg-surface-hover"
          >
            {theme === "dark" ? <Sun className="w-4 h-4 shrink-0" /> : <Moon className="w-4 h-4 shrink-0" />}
            {!collapsed && <span>{theme === "dark" ? "Light Mode" : "Dark Mode"}</span>}
          </button>
          <button
            onClick={() => void logout()}
            className="w-full flex items-center gap-3 px-3 py-2 rounded-xl text-sm text-rose-400 hover:bg-rose-500/10"
          >
            <LogOut className="w-4 h-4 shrink-0" />
            {!collapsed && <span>Lock / Sign Out</span>}
          </button>
        </div>
      </aside>

      {/* Main Content */}
      <div className="flex-1 flex flex-col min-w-0">
        {/* Topbar */}
        <header className="h-14 px-6 border-b border-border bg-surface/80 backdrop-blur flex items-center justify-between gap-4 shrink-0">
          <div className="flex items-center gap-3 min-w-0">
            <span className="text-xs px-2.5 py-1 rounded-full bg-emerald-500/10 text-emerald-400 font-medium border border-emerald-500/20">
              Offline Local SQLite
            </span>
            {status?.mustChangePassword && (
              <NavLink
                to="/settings"
                className="flex items-center gap-1.5 text-xs px-2.5 py-1 rounded-full bg-amber-500/10 text-amber-400 border border-amber-500/20 hover:bg-amber-500/20"
              >
                <AlertTriangle className="w-3.5 h-3.5" />
                Default PIN active — change password in Settings
              </NavLink>
            )}
          </div>
          <div className="flex items-center gap-2">
            <button
              onClick={() => setShowCalc((s) => !s)}
              className="flex items-center gap-2 px-3 py-1.5 rounded-xl bg-surface-hover hover:bg-brand/15 text-sm text-foreground border border-border"
            >
              <Calculator className="w-4 h-4 text-brand" />
              <span>Calculator</span>
            </button>
          </div>
        </header>

        {/* Startup warnings banner */}
        {status && status.startupWarnings.length > 0 && (
          <div className="bg-amber-500/10 border-b border-amber-500/20 px-6 py-2 text-xs text-amber-300 flex items-center gap-2">
            <AlertTriangle className="w-4 h-4 shrink-0" />
            <span>{status.startupWarnings.join(" • ")}</span>
          </div>
        )}

        <main className="flex-1 p-6 overflow-y-auto custom-scrollbar">{children}</main>
      </div>

      {showCalc && <CalculatorWidget onClose={() => setShowCalc(false)} />}
    </div>
  );
}
