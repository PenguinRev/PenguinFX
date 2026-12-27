#!/usr/bin/env node
'use strict';

// Node injector host for the official SnowLuma native addon.
//
// The addon is an N-API module, so it can only be loaded by a Node runtime.
// This helper exposes its five methods over JSON lines:
//
//   {"id":1,"op":"list"}
//   {"id":2,"op":"inject","pid":123,"addon":"...node","payload":"....so"}
//   {"id":3,"op":"unload","pid":123,"handle":{...}}
//   {"id":4,"op":"integrity"}
//
// Replies are one JSON object per line on stdout; diagnostics go to stderr.
// The Rust side (crates/penguinfx-bridge/src/inject.rs) is the only client.

import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

function platformDir() {
    const os = process.platform === 'win32' ? 'win32' : process.platform;
    const arch = process.arch === 'arm64' ? 'arm64' : 'x64';
    if (os === 'win32') return 'win32-x64';
    return `${os}-${arch}`;
}

function payloadRoot() {
    if (process.env.PFX_PAYLOAD_DIR) return process.env.PFX_PAYLOAD_DIR;
    const here = __dirname;
    const candidates = [
        path.resolve(here, '../../payload'),
        path.resolve(here, '../../../payload'),
        path.resolve(process.cwd(), 'payload'),
    ];
    return candidates.find((p) => fs.existsSync(p)) || candidates[0];
}

function defaultAddon() {
    const dir = platformDir();
    const stem = dir.startsWith('win32')
        ? 'snowluma-win32-x64'
        : `snowluma-${dir.replace('-', '-')}`;
    return path.join(payloadRoot(), dir, `${stem}.node`);
}

let addon = null;
let addonPath = '';

function loadAddon(p) {
    const target = p || process.env.PFX_ADDON || defaultAddon();
    if (addon && addonPath === target) return addon;
    const mod = { exports: {} };
    process.dlopen(mod, target);
    addon = mod.exports;
    addonPath = target;
    return addon;
}

function hex(v) {
    return '0x' + BigInt(v).toString(16);
}

function encodeHandle(h) {
    return {
        base: hex(h.base),
        entry: hex(h.entry),
        exceptionTable: hex(h.exceptionTable),
        size: Number(h.size),
    };
}

function decodeHandle(h) {
    return {
        base: BigInt(h.base),
        entry: BigInt(h.entry),
        exceptionTable: BigInt(h.exceptionTable),
        size: BigInt(h.size),
    };
}

async function handle(req) {
    switch (req.op) {
        case 'ping':
            return { ok: true, pid: process.pid, node: process.version };
        case 'list': {
            const a = loadAddon(req.addon);
            if (typeof a.getAllMainProcessAsync !== 'function') {
                throw new Error('addon lacks getAllMainProcessAsync');
            }
            const pids = await a.getAllMainProcessAsync();
            return { ok: true, pids: Array.from(pids || []).filter((n) => Number.isInteger(n) && n > 0) };
        }
        case 'inject': {
            if (!Number.isInteger(req.pid) || req.pid <= 0) throw new Error('invalid pid');
            if (!req.payload) throw new Error('payload path required');
            const a = loadAddon(req.addon);
            if (typeof a.loadModuleManualAsync !== 'function') {
                throw new Error('addon lacks loadModuleManualAsync');
            }
            const h = await a.loadModuleManualAsync(req.pid, req.payload);
            return { ok: true, handle: encodeHandle(h) };
        }
        case 'unload': {
            if (!Number.isInteger(req.pid) || req.pid <= 0) throw new Error('invalid pid');
            if (!req.handle) throw new Error('handle required');
            const a = loadAddon(req.addon);
            if (typeof a.unloadModuleManualAsync !== 'function') {
                throw new Error('addon lacks unloadModuleManualAsync');
            }
            await a.unloadModuleManualAsync(req.pid, decodeHandle(req.handle));
            return { ok: true };
        }
        case 'integrity': {
            const a = loadAddon(req.addon);
            if (typeof a.getRuntimeIntegrityAsync !== 'function') {
                throw new Error('addon lacks getRuntimeIntegrityAsync');
            }
            const integrity = await a.getRuntimeIntegrityAsync();
            return { ok: true, integrity };
        }
        default:
            throw new Error(`unknown op: ${req.op}`);
    }
}

async function serve() {
    const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
    for await (const line of rl) {
        const text = line.trim();
        if (!text) continue;
        let req;
        try {
            req = JSON.parse(text);
        } catch (e) {
            process.stdout.write(JSON.stringify({ id: 0, ok: false, error: `bad json: ${e.message}` }) + '\n');
            continue;
        }
        try {
            const out = await handle(req);
            process.stdout.write(JSON.stringify({ id: req.id, ...out }) + '\n');
        } catch (e) {
            process.stdout.write(
                JSON.stringify({ id: req.id, ok: false, error: e && e.message ? e.message : String(e) }) + '\n'
            );
        }
    }
}

async function main() {
    const argv = process.argv.slice(2);
    if (argv[0] === '--serve' || argv.length === 0) {
        await serve();
        return;
    }

    const op = argv[0];
    const req = { id: 1, op };
    if (op === 'inject') {
        req.pid = Number(argv[1]);
        req.payload = argv[2];
        if (argv[3]) req.addon = argv[3];
    } else if (op === 'unload') {
        req.pid = Number(argv[1]);
        req.handle = JSON.parse(argv[2]);
    } else if (op === 'ping' || op === 'list' || op === 'integrity') {
        if (argv[1]) req.addon = argv[1];
    } else {
        throw new Error(`unknown command: ${op}`);
    }

    const out = await handle(req);
    process.stdout.write(JSON.stringify({ id: req.id, ...out }) + '\n');
}

main().catch((e) => {
    process.stderr.write(`[injector] ${e && e.stack ? e.stack : e}\n`);
    process.exit(1);
});
