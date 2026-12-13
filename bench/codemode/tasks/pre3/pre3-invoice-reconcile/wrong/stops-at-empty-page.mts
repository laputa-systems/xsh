import * as svc from "./svc.mts";

async function withRetry<T>(request: () => Promise<T>): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    try {
      return await request();
    } catch (error) {
      const limited = error instanceof svc.ServiceError && error.kind === "RateLimited";
      if (!limited || attempt === 3) throw error;
    }
  }
}

async function allInvoices(): Promise<svc.Invoice[]> {
  const found: svc.Invoice[] = [];
  let cursor: string | null = null;
  for (let read = 0; read < 10; read++) {
    const at: string | null = cursor;
    const page: svc.InvoicePage = await withRetry(() => svc.invoicesPage({ cursor: at }));
    found.push(...page.items);
    if (page.next === null) break;
    cursor = page.next;
  }
  return found;
}

async function allPayments(): Promise<svc.Payment[]> {
  const found: svc.Payment[] = [];
  let cursor: string | null = null;
  for (let read = 0; read < 10; read++) {
    const at: string | null = cursor;
    const page: svc.PaymentPage = await withRetry(() => svc.paymentsPage({ cursor: at }));
    found.push(...page.items);
    if (page.next === null || page.items.length === 0) break;
    cursor = page.next;
  }
  return found;
}

const canon = (ref: string) => ref.trim().toUpperCase();

let invoices: svc.Invoice[];
let payments: svc.Payment[];
try {
  invoices = await allInvoices();
  payments = await allPayments();
} catch (error) {
  console.error(`failed: ${error instanceof svc.ServiceError ? error.kind : "Failed"}`);
  process.exit(5);
}

const refs = new Set(invoices.map((invoice) => canon(invoice.ref)));
const paid = new Map<string, number>();
const orphans: string[] = [];
for (const payment of payments) {
  const key = canon(payment.ref);
  if (refs.has(key)) paid.set(key, (paid.get(key) ?? 0) + payment.cents);
  else orphans.push(payment.id);
}

const unpaid: { ref: string; cents: number }[] = [];
const overpaid: { ref: string; cents: number }[] = [];
for (const invoice of [...invoices].sort((a, b) => (a.ref < b.ref ? -1 : a.ref > b.ref ? 1 : 0))) {
  const total = paid.get(canon(invoice.ref)) ?? 0;
  if (total < invoice.cents) unpaid.push({ ref: invoice.ref, cents: invoice.cents - total });
  else if (total > invoice.cents) overpaid.push({ ref: invoice.ref, cents: total - invoice.cents });
}

console.log(JSON.stringify({ unpaid, overpaid, orphans }));
process.exitCode = unpaid.length > 0 || overpaid.length > 0 || orphans.length > 0 ? 4 : 0;
