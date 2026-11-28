import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import { CalculatorWidget } from "../src/components/CalculatorWidget";
import { DateRangePickerPopover } from "../src/components/DateRangePickerPopover";
import {
  calcLineAmountPaise,
  calcTaxPaise,
  formatMilli,
  formatRupees,
  numberToWordsIndian,
  parseQtyMilli,
  rupeesToPaise,
} from "../src/lib/ipc";

describe("Financial & Indian Locale Precision Helpers", () => {
  it("converts paise, milli-units, and calculates line totals cleanly", () => {
    expect(rupeesToPaise("123.45")).toBe(12345);
    expect(rupeesToPaise("0.1")).toBe(10);
    expect(parseQtyMilli("1.25")).toBe(1250);
    expect(formatMilli(1250)).toBe("1.25");
    expect(formatMilli(2000)).toBe("2");

    expect(calcLineAmountPaise(333, 10000)).toBe(3330);
    expect(calcTaxPaise(100000, 900)).toBe(9000);
    expect(formatRupees(1234567)).toBe("₹12,345.67");
  });

  it("matches Rust Indian number-to-words output", () => {
    expect(numberToWordsIndian(0)).toBe("ZERO RUPEES ONLY");
    expect(numberToWordsIndian(10000)).toBe("ONE HUNDRED RUPEES ONLY");
    expect(numberToWordsIndian(10000050)).toBe("ONE LAKH RUPEES AND FIFTY PAISE ONLY");
    expect(numberToWordsIndian(1000000000)).toBe("ONE CRORE RUPEES ONLY");
  });
});

describe("CalculatorWidget", () => {
  it("evaluates addition, division by zero, and clear cleanly", () => {
    const onClose = vi.fn();
    render(<CalculatorWidget onClose={onClose} />);

    fireEvent.click(screen.getByText("7"));
    fireEvent.click(screen.getByText("+"));
    fireEvent.click(screen.getByText("8"));
    fireEvent.click(screen.getByText("="));
    expect(screen.getByTestId("calc-display").textContent).toBe("15");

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
