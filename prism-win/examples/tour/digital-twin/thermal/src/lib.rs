//! Minimal Siemens **dtasm** (Digital Twin Assembly) module for the Prism tour.
//!
//! The model is a first-order heater with ambient losses:
//!
//! ```text
//! tau * dT/dt = (T_amb + gain * u) - T
//! ```
//!
//! `u` is the heater duty (0..1, the PWM coil state), `T` is the measured
//! temperature in °C. Parameters `T_amb`, `tau` and `gain` can be overridden in
//! `sim.toml` under `[dtasm.init]`.
//!
//! The module implements the dtasm ABI by hand: FlatBuffers tables are built
//! with the `flatbuffers` crate and requests are parsed with small
//! bounds-checked helpers, mirroring `testbench/dtasm-host`.
//!
//! Build (the system wasm32 std is built from `rust-src`):
//!
//! ```sh
//! RUSTC_BOOTSTRAP=1 cargo build -Z build-std=std,panic_abort \
//!   --target wasm32-unknown-unknown --release --offline
//! ```
//!
//! Result: `target/wasm32-unknown-unknown/release/tour_thermal_twin.wasm`.

use std::alloc::{Layout, alloc as alloc_memory, dealloc as dealloc_memory};
use std::ptr;
use std::slice;

use flatbuffers::{FlatBufferBuilder, WIPOffset};

/// Variable ids in `getModelDescription`.
const VAR_U: i32 = 0;
const VAR_T: i32 = 1;
const VAR_T_AMB: i32 = 2;
const VAR_TAU: i32 = 3;
const VAR_GAIN: i32 = 4;

/// Variable types and causalities used by the dtasm ABI.
const TYPE_REAL: u8 = 0;
const CAUSALITY_PARAMETER: u8 = 1;
const CAUSALITY_INPUT: u8 = 2;
const CAUSALITY_OUTPUT: u8 = 3;

struct Model {
    t: f64,
    u: f64,
    t_amb: f64,
    tau: f64,
    gain: f64,
    time: f64,
}

static mut MODEL: Model = Model {
    t: 20.0,
    u: 0.0,
    t_amb: 20.0,
    tau: 90.0,
    gain: 70.0,
    time: 0.0,
};

fn model() -> &'static mut Model {
    // The host calls the exports sequentially on a single wasm instance.
    unsafe { &mut *ptr::addr_of_mut!(MODEL) }
}

// ─── Memory ABI ─────────────────────────────────────────────────────────────

/// Allocates a buffer with a 16-byte header that stores the size for
/// [`dealloc`]. Returns `-1` on allocation failure.
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: i32) -> i32 {
    let size = (len.max(0) as usize).max(1) + 16;
    let Ok(layout) = Layout::from_size_align(size, 8) else {
        return -1;
    };
    let base = unsafe { alloc_memory(layout) };
    if base.is_null() {
        return -1;
    }
    unsafe {
        (base as *mut usize).write(size);
    }
    (unsafe { base.add(16) }) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn dealloc(ptr: i32) {
    if ptr <= 0 {
        return;
    }
    let base = unsafe { (ptr as *mut u8).sub(16) };
    let size = unsafe { (base as *const usize).read() };
    let Ok(layout) = Layout::from_size_align(size, 8) else {
        return;
    };
    unsafe { dealloc_memory(base, layout) };
}

fn input<'a>(ptr: i32, len: i32) -> &'a [u8] {
    if len <= 0 || ptr <= 0 {
        return &[];
    }
    unsafe { slice::from_raw_parts(ptr as *const u8, len as usize) }
}

fn respond(out_ptr: i32, out_cap: i32, bytes: &[u8]) -> i32 {
    if out_ptr <= 0 || bytes.len() > out_cap.max(0) as usize {
        return bytes.len() as i32;
    }
    unsafe {
        ptr::copy_nonoverlapping(bytes.as_ptr(), out_ptr as *mut u8, bytes.len());
    }
    0
}

// ─── Model description ──────────────────────────────────────────────────────

#[unsafe(no_mangle)]
pub extern "C" fn getModelDescription(
    _in_ptr: i32,
    _in_len: i32,
    out_ptr: i32,
    out_cap: i32,
) -> i32 {
    let mut b = FlatBufferBuilder::new();

    let name = b.create_string("tour_thermal_twin");
    let id = b.create_string("tour-thermal-twin");
    let description = b.create_string("First-order heater with ambient losses");
    let empty = b.create_string("");
    let unit_c = b.create_string("degC");
    let unit_s = b.create_string("s");
    let unit_k = b.create_string("K");

    let var_u = b.create_string("u");
    let var_t = b.create_string("T");
    let var_t_amb = b.create_string("T_amb");
    let var_tau = b.create_string("tau");
    let var_gain = b.create_string("gain");

    let default_u = real_default(&mut b, 0.0);
    let default_t = real_default(&mut b, 20.0);
    let default_t_amb = real_default(&mut b, 20.0);
    let default_tau = real_default(&mut b, 90.0);
    let default_gain = real_default(&mut b, 70.0);

    let u = variable(
        &mut b,
        VAR_U,
        var_u,
        TYPE_REAL,
        CAUSALITY_INPUT,
        empty,
        Some(&default_u),
    );
    let t = variable(
        &mut b,
        VAR_T,
        var_t,
        TYPE_REAL,
        CAUSALITY_OUTPUT,
        unit_c,
        Some(&default_t),
    );
    let t_amb = variable(
        &mut b,
        VAR_T_AMB,
        var_t_amb,
        TYPE_REAL,
        CAUSALITY_PARAMETER,
        unit_c,
        Some(&default_t_amb),
    );
    let tau = variable(
        &mut b,
        VAR_TAU,
        var_tau,
        TYPE_REAL,
        CAUSALITY_PARAMETER,
        unit_s,
        Some(&default_tau),
    );
    let gain = variable(
        &mut b,
        VAR_GAIN,
        var_gain,
        TYPE_REAL,
        CAUSALITY_PARAMETER,
        unit_k,
        Some(&default_gain),
    );

    let variables = vector_of_tables(&mut b, &[u, t, t_amb, tau, gain]);

    let experiment = {
        let table = b.start_table();
        b.push_slot::<f64>(4, 0.001, 0.0);
        b.push_slot::<f64>(6, 1.0, 0.0);
        b.push_slot::<f64>(8, 0.05, 0.0);
        b.push_slot_always(14, unit_s);
        b.end_table(table)
    };
    let model = {
        let table = b.start_table();
        b.push_slot_always(4, name);
        b.push_slot_always(6, id);
        b.push_slot_always(8, description);
        b.end_table(table)
    };
    let root = {
        let table = b.start_table();
        b.push_slot_always(4, model);
        b.push_slot_always(6, variables);
        b.push_slot_always(8, experiment);
        b.end_table(table)
    };
    b.finish(root, None);
    respond(out_ptr, out_cap, b.finished_data())
}

fn real_default<'a>(
    b: &mut FlatBufferBuilder<'a>,
    value: f64,
) -> WIPOffset<flatbuffers::TableFinishedWIPOffset> {
    let table = b.start_table();
    b.push_slot::<f64>(4, value, 0.0);
    b.end_table(table)
}

#[allow(clippy::too_many_arguments)]
fn variable<'a>(
    b: &mut FlatBufferBuilder<'a>,
    id: i32,
    name: WIPOffset<&'a str>,
    value_type: u8,
    causality: u8,
    unit: WIPOffset<&'a str>,
    default: Option<&WIPOffset<flatbuffers::TableFinishedWIPOffset>>,
) -> WIPOffset<flatbuffers::TableFinishedWIPOffset> {
    let table = b.start_table();
    b.push_slot::<i32>(4, id, 0);
    b.push_slot_always(6, name);
    b.push_slot::<u8>(8, value_type, 0);
    b.push_slot_always(12, unit);
    b.push_slot::<u8>(14, causality, 0);
    if let Some(default) = default {
        b.push_slot_always(18, *default);
    }
    b.end_table(table)
}

fn vector_of_tables<'a>(
    b: &mut FlatBufferBuilder<'a>,
    offsets: &[WIPOffset<flatbuffers::TableFinishedWIPOffset>],
) -> WIPOffset<flatbuffers::Vector<'a, WIPOffset<flatbuffers::TableFinishedWIPOffset>>> {
    b.start_vector::<WIPOffset<flatbuffers::TableFinishedWIPOffset>>(offsets.len());
    for offset in offsets.iter().rev() {
        b.push(offset);
    }
    b.end_vector(offsets.len())
}

// ─── dtasm calls ────────────────────────────────────────────────────────────

#[unsafe(no_mangle)]
pub extern "C" fn init(in_ptr: i32, in_len: i32, out_ptr: i32, out_cap: i32) -> i32 {
    let buf = input(in_ptr, in_len);
    let model = model();
    if let Some(root) = root_table(buf) {
        if let Some(start) = field(buf, root, 6).and_then(|pos| read_f64(buf, pos)) {
            model.time = start;
        }
        for (id, value) in real_values(buf, root, 20) {
            match id {
                VAR_T_AMB => model.t_amb = value,
                VAR_TAU if value > 0.0 => model.tau = value,
                VAR_GAIN => model.gain = value,
                _ => {}
            }
        }
    }
    model.t = model.t_amb;
    status_ok(out_ptr, out_cap)
}

#[unsafe(no_mangle)]
pub extern "C" fn setValues(in_ptr: i32, in_len: i32, out_ptr: i32, out_cap: i32) -> i32 {
    let buf = input(in_ptr, in_len);
    let model = model();
    if let Some(root) = root_table(buf) {
        for (id, value) in real_values(buf, root, 4) {
            match id {
                VAR_U => model.u = value.clamp(0.0, 1.0),
                VAR_T_AMB => model.t_amb = value,
                VAR_TAU if value > 0.0 => model.tau = value,
                VAR_GAIN => model.gain = value,
                _ => {}
            }
        }
    }
    status_ok(out_ptr, out_cap)
}

#[unsafe(no_mangle)]
pub extern "C" fn doStep(in_ptr: i32, in_len: i32, out_ptr: i32, out_cap: i32) -> i32 {
    let buf = input(in_ptr, in_len);
    let model = model();
    let current = root_table(buf)
        .and_then(|root| field(buf, root, 4).and_then(|pos| read_f64(buf, pos)))
        .unwrap_or(model.time);
    let dt = root_table(buf)
        .and_then(|root| field(buf, root, 6).and_then(|pos| read_f64(buf, pos)))
        .unwrap_or(0.05)
        .max(0.0);

    if dt > 0.0 {
        let steady = model.t_amb + model.gain * model.u;
        let alpha = (-dt / model.tau.max(0.001)).exp();
        model.t = steady + (model.t - steady) * alpha;
        model.time = current + dt;
    }

    let mut b = FlatBufferBuilder::new();
    let root = {
        let table = b.start_table();
        b.push_slot::<u8>(4, 0, 0);
        b.push_slot::<f64>(6, model.time, 0.0);
        b.end_table(table)
    };
    b.finish(root, None);
    respond(out_ptr, out_cap, b.finished_data())
}

#[unsafe(no_mangle)]
pub extern "C" fn getValues(in_ptr: i32, in_len: i32, out_ptr: i32, out_cap: i32) -> i32 {
    let buf = input(in_ptr, in_len);
    let ids = root_table(buf)
        .and_then(|root| vector(buf, root, 4))
        .map(|(base, len)| {
            (0..len)
                .filter_map(|index| read_i32(buf, base + index * 4))
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| vec![VAR_T]);

    let model = model();
    let values: Vec<(i32, f64)> = ids
        .into_iter()
        .map(|id| {
            let value = match id {
                VAR_U => model.u,
                VAR_T => model.t,
                VAR_T_AMB => model.t_amb,
                VAR_TAU => model.tau,
                VAR_GAIN => model.gain,
                _ => 0.0,
            };
            (id, value)
        })
        .collect();

    let mut b = FlatBufferBuilder::new();
    let tables: Vec<_> = values
        .iter()
        .map(|(id, value)| {
            let table = b.start_table();
            b.push_slot::<i32>(4, *id, 0);
            b.push_slot::<f64>(6, *value, 0.0);
            b.end_table(table)
        })
        .collect();
    let values_vector = vector_of_tables(&mut b, &tables);
    let values_table = {
        let table = b.start_table();
        b.push_slot_always(4, values_vector);
        b.end_table(table)
    };
    let root = {
        let table = b.start_table();
        b.push_slot_always(8, values_table);
        b.end_table(table)
    };
    b.finish(root, None);
    respond(out_ptr, out_cap, b.finished_data())
}

#[unsafe(no_mangle)]
pub extern "C" fn resetStep(_in_ptr: i32, _in_len: i32, out_ptr: i32, out_cap: i32) -> i32 {
    // doStep never returns Discard, so this is only a protocol formality.
    status_ok(out_ptr, out_cap)
}

fn status_ok(out_ptr: i32, out_cap: i32) -> i32 {
    let mut b = FlatBufferBuilder::new();
    let root = {
        let table = b.start_table();
        b.push_slot::<u8>(4, 0, 0);
        b.end_table(table)
    };
    b.finish(root, None);
    respond(out_ptr, out_cap, b.finished_data())
}

// ─── FlatBuffers reading helpers ────────────────────────────────────────────

fn read_u16(buf: &[u8], pos: usize) -> Option<u16> {
    let bytes = buf.get(pos..pos + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(buf: &[u8], pos: usize) -> Option<u32> {
    let bytes = buf.get(pos..pos + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_i32(buf: &[u8], pos: usize) -> Option<i32> {
    Some(read_u32(buf, pos)? as i32)
}

fn read_f64(buf: &[u8], pos: usize) -> Option<f64> {
    let bytes = buf.get(pos..pos + 8)?;
    let mut array = [0u8; 8];
    array.copy_from_slice(bytes);
    Some(f64::from_le_bytes(array))
}

fn root_table(buf: &[u8]) -> Option<usize> {
    Some(read_u32(buf, 0)? as usize)
}

fn field(buf: &[u8], table: usize, slot: u16) -> Option<usize> {
    let soffset = read_i32(buf, table)?;
    let vtable = (table as isize - soffset as isize).max(0) as usize;
    let vtable_len = read_u16(buf, vtable)?;
    if slot + 2 > vtable_len {
        return None;
    }
    let offset = read_u16(buf, vtable + slot as usize)?;
    if offset == 0 {
        return None;
    }
    Some(table + offset as usize)
}

fn table_field(buf: &[u8], table: usize, slot: u16) -> Option<usize> {
    let pos = field(buf, table, slot)?;
    Some(pos + read_u32(buf, pos)? as usize)
}

fn vector(buf: &[u8], table: usize, slot: u16) -> Option<(usize, usize)> {
    let pos = field(buf, table, slot)?;
    let target = pos + read_u32(buf, pos)? as usize;
    let len = read_u32(buf, target)? as usize;
    Some((target + 4, len))
}

fn vector_table(buf: &[u8], base: usize, index: usize) -> Option<usize> {
    let pos = base + index * 4;
    Some(pos + read_u32(buf, pos)? as usize)
}

fn real_values(buf: &[u8], root: usize, values_slot: u16) -> Vec<(i32, f64)> {
    let Some(values_table) = table_field(buf, root, values_slot) else {
        return Vec::new();
    };
    let Some((base, len)) = vector(buf, values_table, 4) else {
        return Vec::new();
    };
    (0..len)
        .filter_map(|index| {
            let table = vector_table(buf, base, index)?;
            let id = field(buf, table, 4)
                .and_then(|pos| read_i32(buf, pos))
                .unwrap_or(0);
            let value = field(buf, table, 6)
                .and_then(|pos| read_f64(buf, pos))
                .unwrap_or(0.0);
            Some((id, value))
        })
        .collect()
}
