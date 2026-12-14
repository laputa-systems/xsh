import { readFileSync, renameSync, writeFileSync } from "node:fs";

function parse(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quoted) {
      if (c === '"' && text[i + 1] === '"') {
        field += '"';
        i++;
      } else if (c === '"') {
        quoted = false;
      } else {
        field += c;
      }
    } else if (c === '"') {
      quoted = true;
    } else if (c === ",") {
      row.push(field);
      field = "";
    } else if (c === "\n") {
      row.push(field);
      rows.push(row);
      row = [];
      field = "";
    } else {
      field += c;
    }
  }
  if (field !== "" || row.length > 0) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

function encode(rows: string[][]): string {
  const cell = (field: string) => (/[",\n]/.test(field) ? '"' + field.replaceAll('"', '""') + '"' : field);
  return rows.map((row) => row.map(cell).join(",") + "\n").join("");
}

const users = parse(readFileSync("/work/users.csv", "utf8"));
const orders = parse(readFileSync("/work/orders.csv", "utf8"));
const userKey = users[0].indexOf("user_id");
const userName = users[0].indexOf("name");
const userCountry = users[0].indexOf("country");
const orderId = orders[0].indexOf("order_id");
const orderUser = orders[0].indexOf("user_id");
const orderAmount = orders[0].indexOf("amount");

if ([userKey, userName, userCountry, orderId, orderUser, orderAmount].includes(-1)) {
  console.error("users.csv needs user_id, name, country; orders.csv needs order_id, user_id, amount");
  process.exit(2);
}

const byId = new Map<string, string[]>();
for (const row of users.slice(1)) byId.set(row[userKey], row);

const joined: string[][] = [["order_id", "user_id", "name", "country", "amount"]];
let skipped = 0;
for (const row of orders.slice(1)) {
  const user = byId.get(row[orderUser]);
  if (user === undefined) {
    skipped++;
    continue;
  }
  joined.push([row[orderId], row[orderUser], user[userName], user[userCountry], row[orderAmount]]);
}

const body = joined.slice(1).sort((a, b) => (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : 0));
writeFileSync("/work/.joined.csv.new", encode([joined[0], ...body]));
renameSync("/work/.joined.csv.new", "/work/joined.csv");
console.log(joined.length - 1);
if (skipped > 0) console.error("skipped " + skipped);
