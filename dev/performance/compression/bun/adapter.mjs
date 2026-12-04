import * as fs from 'node:fs';
import * as path from 'node:path';
import * as zlib from 'node:zlib';
import { pipeline } from 'node:stream/promises';

class UsageError extends Error {}
const usage = 'Usage: adapter MODE ACTION CODEC LEVEL INPUT OUTPUT [ITERATIONS]';
const cancellation = new AbortController();
let terminatingSignal;
const signalHandlers = new Map(['SIGINT', 'SIGTERM', 'SIGHUP', 'SIGQUIT'].map(signal => [signal, () => {
  terminatingSignal = signal;
  for (const [name, handler] of signalHandlers) process.removeListener(name, handler);
  cancellation.abort();
}]));
for (const [name, handler] of signalHandlers) process.once(name, handler);
async function main() {
if (process.argv.length === 3 && ['-h', '--help'].includes(process.argv[2])) {
  process.stdout.write(`${usage}\nModes: stream, file, repeat-file, buffer-stream, buffer-file, repeat-buffer-file, repeat-buffer.\nSIGINT, SIGTERM, SIGHUP, and SIGQUIT abort the active operation, clean temporary files, and terminate by the same signal; a second signal forces termination. Ctrl-C has shell status 130.\n`);
  return;
}
const [mode, action, format, requested, input, output, iterations, ...extra] = process.argv.slice(2);
const modes = ['stream', 'file', 'repeat-file', 'buffer-stream', 'buffer-file', 'repeat-buffer-file', 'repeat-buffer'];
const repeat = mode?.startsWith('repeat-');
const memory = mode === 'repeat-buffer';
const stream = mode === 'stream' || mode === 'buffer-stream';
const buffer = mode?.includes('buffer');
function requireArgument(condition, message) { if (!condition) throw new UsageError(message); }
function checkCancelled() { if (cancellation.signal.aborted) throw new Error('interrupted'); }
async function interruptible(operation) {
  let onAbort;
  const interrupted = new Promise((_, reject) => {
    onAbort = () => reject(new Error('interrupted'));
    if (cancellation.signal.aborted) onAbort();
    else cancellation.signal.addEventListener('abort', onAbort, { once: true });
  });
  try { return await Promise.race([operation, interrupted]); }
  finally { cancellation.signal.removeEventListener('abort', onAbort); }
}
requireArgument(modes.includes(mode), 'unsupported mode');
requireArgument(action === 'compress' || action === 'decompress', 'unsupported action');
requireArgument(format === 'gzip' || format === 'zstd', 'unsupported codec');
requireArgument(input !== undefined && output !== undefined && extra.length === 0, 'expected mode action codec level input output [iterations]');
requireArgument(repeat ? iterations !== undefined : iterations === undefined, 'invalid iteration count');
requireArgument(stream ? input === '-' && output === '-' : input !== '-' && output !== '-', 'invalid paths');
const count = repeat && /^\d+$/.test(iterations) ? Number(iterations) : repeat ? 0 : 1;
requireArgument(Number.isSafeInteger(count) && count >= 1 && count <= 10000, 'iterations must be 1..10000');
const validLevels = format === 'gzip' ? ['1', '4', '5', '6', '9'] : ['1', '3', '6', '9'];
requireArgument(requested === 'default' || requested === 'applet-default' || validLevels.includes(requested), 'unsupported level');
const level = requested === 'default' ? undefined : requested === 'applet-default' ? (format === 'gzip' ? 6 : 3) : Number(requested);

function encoder() {
  if (format === 'gzip') return action === 'compress' ? zlib.createGzip(level === undefined ? {} : { level }) : zlib.createGunzip();
  const make = action === 'compress' ? zlib.createZstdCompress : zlib.createZstdDecompress;
  requireArgument(typeof make === 'function', 'pinned Bun lacks node:zlib zstd streaming');
  if (action === 'decompress' || level === undefined) return make();
  const constants = zlib.constants;
  requireArgument(constants.ZSTD_c_compressionLevel !== undefined && constants.ZSTD_c_checksumFlag !== undefined, 'pinned Bun lacks zstd parameter constants');
  return make({ params: { [constants.ZSTD_c_compressionLevel]: level, [constants.ZSTD_c_checksumFlag]: 1 } });
}
function convert(bytes) {
  const name = format === 'gzip' ? (action === 'compress' ? 'gzipSync' : 'gunzipSync') : (action === 'compress' ? 'zstdCompressSync' : 'zstdDecompressSync');
  requireArgument(typeof Bun[name] === 'function', `pinned Bun lacks Bun.${name}`);
  return action === 'compress' && level !== undefined ? Bun[name](bytes, { level }) : Bun[name](bytes);
}
function writeAll(fd, bytes) {
  let offset = 0;
  while (offset < bytes.length) {
    const n = fs.writeSync(fd, bytes, offset, bytes.length - offset);
    if (n <= 0) throw new Error('short output write');
    offset += n;
  }
}
let serial = 0;
const streamFs = {
  read: fs.read,
  write: fs.write,
  writev: fs.writev,
  close: (_fd, callback) => queueMicrotask(() => callback(null)),
};
async function fileOperation() {
  let source = fs.openSync(input, 'r');
  let target;
  let temp;
  let primary;
  try {
    const stat = fs.fstatSync(source);
    try {
      const existing = fs.statSync(output);
      requireArgument(existing.dev !== stat.dev || existing.ino !== stat.ino, 'source and destination are the same file');
    } catch (error) { if (error.code !== 'ENOENT') throw error; }
    const candidate = path.join(path.dirname(output), `.${path.basename(output)}.codec-${process.pid}-${serial++}`);
    target = fs.openSync(candidate, 'wx', 0o600);
    temp = candidate;
    if (buffer) {
      writeAll(target, convert(fs.readFileSync(source)));
    } else {
      const reader = fs.createReadStream(input, { fd: source, autoClose: false, fs: streamFs });
      const writer = fs.createWriteStream(temp, { fd: target, autoClose: false, fs: streamFs });
      await interruptible(pipeline(reader, encoder(), writer, { signal: cancellation.signal }));
    }
    await new Promise(resolve => setImmediate(resolve));
    checkCancelled();
    fs.fchmodSync(target, stat.mode & 0o7777);
    fs.futimesSync(target, stat.atimeMs / 1000, stat.mtimeMs / 1000);
    fs.fsyncSync(target);
    fs.closeSync(target); target = undefined;
    fs.closeSync(source); source = undefined;
    fs.renameSync(temp, output); temp = undefined;
  } catch (error) {
    primary = error;
    throw error;
  } finally {
    const errors = [];
    if (!cancellation.signal.aborted) {
      try { if (target !== undefined) fs.closeSync(target); } catch (error) { errors.push(error); }
      try { if (source !== undefined) fs.closeSync(source); } catch (error) { errors.push(error); }
    }
    try { if (temp !== undefined) fs.unlinkSync(temp); } catch (error) { if (error.code !== 'ENOENT') errors.push(error); }
    if (errors.length) {
      if (primary) for (const error of errors) console.error(`cleanup failure: ${error.message}`);
      else throw new AggregateError(errors, 'cleanup failed');
    }
  }
}
async function execute() {
  if (stream) {
    if (buffer) writeAll(1, convert(fs.readFileSync(0)));
    else await pipeline(process.stdin, encoder(), process.stdout, { signal: cancellation.signal });
    return;
  }
  const samples = [];
  if (memory) {
    const sourceStat = fs.statSync(input);
    try {
      const existing = fs.statSync(output);
      requireArgument(existing.dev !== sourceStat.dev || existing.ino !== sourceStat.ino, 'source and destination are the same file');
    } catch (error) { if (error.code !== 'ENOENT') throw error; }
    const bytes = fs.readFileSync(input);
    let result;
    for (let i = 0; i < count; i++) {
      const start = process.hrtime.bigint();
      result = convert(bytes);
      samples.push(process.hrtime.bigint() - start);
      await new Promise(resolve => setImmediate(resolve));
      checkCancelled();
    }
    fs.writeFileSync(output, result);
  } else {
    for (let i = 0; i < count; i++) {
      const start = repeat ? process.hrtime.bigint() : 0n;
      await fileOperation();
      if (repeat) samples.push(process.hrtime.bigint() - start);
    }
  }
  if (repeat) process.stdout.write(samples.map((n, i) => `${i}\t${n}\n`).join(''));
}
await execute();
}
main().catch(error => {
  if (error instanceof UsageError) { console.error(`${error.message}\n${usage}`); process.exitCode = 2; }
  else if (cancellation.signal.aborted &&
           (error.name === 'AbortError' || error.message === 'interrupted')) { console.error('interrupted'); }
  else { console.error(error.stack || error); process.exitCode = 1; }
}).finally(() => {
  for (const [name, handler] of signalHandlers) process.removeListener(name, handler);
  if (terminatingSignal) process.kill(process.pid, terminatingSignal);
});
