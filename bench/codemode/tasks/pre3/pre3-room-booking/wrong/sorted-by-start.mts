import { readFileSync } from "node:fs";
import * as svc from "./svc.mts";

type Booking = { id: string; start: number; end: number };

const rooms: string[] = [];
for (const raw of readFileSync("/work/rooms.txt", "utf8").split("\n")) {
  const name = raw.replace(/^[ \t]+|[ \t]+$/g, "");
  if (name !== "" && !rooms.includes(name)) rooms.push(name);
}
const bookings = JSON.parse(readFileSync("/work/bookings.json", "utf8")) as Booking[];

const held = new Map<string, Booking[]>(rooms.map((room) => [room, []]));
const assigned: { id: string; room: string; reservation: string }[] = [];
const unassigned: string[] = [];
const failed: { id: string; kind: string }[] = [];

for (const booking of [...bookings].sort((a, b) => a.start - b.start)) {
  let settled = false;
  for (const room of rooms) {
    if (held.get(room)!.some((other) => booking.start < other.end && other.start < booking.end)) continue;
    try {
      const made = await svc.roomsReserve({ room, booking: booking.id, start: booking.start, end: booking.end });
      held.get(room)!.push(booking);
      assigned.push({ id: booking.id, room, reservation: made.id });
      settled = true;
      break;
    } catch (error) {
      if (!(error instanceof svc.ServiceError)) throw error;
      if (error.kind === "Conflict") continue;
      failed.push({ id: booking.id, kind: error.kind });
      settled = true;
      break;
    }
  }
  if (!settled) unassigned.push(booking.id);
}

console.log(JSON.stringify({ assigned, unassigned, failed }));
process.exitCode = unassigned.length > 0 || failed.length > 0 ? 4 : 0;
