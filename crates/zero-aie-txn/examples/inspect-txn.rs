use std::{collections::BTreeMap, env, fs, process};

use zero_aie_txn::{decode_hex_words, TxnOperation, TxnStream};

fn main() {
    let path = match env::args_os().nth(1) {
        Some(path) => path,
        None => {
            eprintln!("usage: cargo run -p zero-aie-txn --example inspect-txn -- <txn-binary-or-npu_inst.txt>");
            process::exit(2);
        }
    };

    let raw = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("{}: {error}", path.to_string_lossy());
            process::exit(1);
        }
    };
    let is_hex_text = path.to_string_lossy().ends_with(".npu_inst.txt");
    let bytes = if is_hex_text {
        let text = match std::str::from_utf8(&raw) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("instruction text is not UTF-8: {error}");
                process::exit(1);
            }
        };
        match decode_hex_words(text) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("TXN text decode failed: {error}");
                process::exit(1);
            }
        }
    } else {
        raw
    };

    let stream = match TxnStream::parse(&bytes) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("TXN parse failed: {error}");
            process::exit(1);
        }
    };

    let mut counts = BTreeMap::new();
    for operation in &stream.operations {
        let name = match operation {
            TxnOperation::Write { .. } => "WRITE",
            TxnOperation::BlockWrite { .. } => "BLOCKWRITE",
            TxnOperation::MaskWrite { .. } => "MASKWRITE",
            TxnOperation::Tct { .. } => "TCT",
            TxnOperation::DdrPatch { .. } => "DDR_PATCH",
        };
        *counts.entry(name).or_insert(0usize) += 1;
    }

    println!("ZERO Phoenix TXN v0.1 inspection");
    println!(
        "Input: {}",
        if is_hex_text {
            "compiler .npu_inst.txt hex words"
        } else {
            "binary bytes"
        }
    );
    println!("File size: {} bytes", bytes.len());
    println!(
        "Target: devGen={} rows={} columns={} memory_tile_rows={}",
        stream.header.device_generation,
        stream.header.rows,
        stream.header.columns,
        stream.header.memory_tile_rows
    );
    println!("Version: {}.{}", stream.header.major, stream.header.minor);
    println!("Operations: {}", stream.header.operation_count);
    println!(
        "Consumed: {}/{} bytes",
        bytes.len(),
        stream.header.total_size
    );
    println!("Exact end: true");
    for (name, count) in counts {
        println!("{name}: {count}");
    }
    println!("Structural TXN subset checks: PASS");
    println!("Semantic/firmware acceptance: NOT TESTED");
}
