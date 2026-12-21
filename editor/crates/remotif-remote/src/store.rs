//! Bounded append-and-sync journal. Held OS file lock; no automatic uncertain replay.
use crate::contract::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::{File, OpenOptions},
    io::{BufRead, BufReader, Seek, SeekFrom, Write},
    path::Path,
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub kind: String,
    pub args: Value,
    pub state: String,
    pub result: Value,
}
pub struct Store {
    file: File,
    pub records: BTreeMap<String, Record>,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(path)
            .map_err(|_| "Cannot open private operation journal")?;
        file.try_lock()
            .map_err(|_| "Operation journal already owned")?;
        if file.metadata().map_err(|_| "Cannot stat journal")?.len() > 64 * 1024 * 1024 {
            return Err("Operation journal capacity reached".into());
        }
        let mut records = BTreeMap::new();
        for line in BufReader::new(&file).lines() {
            let line = line.map_err(|_| "Cannot read operation journal")?;
            if line.len() > 2 * 1024 * 1024 {
                return Err("Oversized journal record".into());
            }
            let r: Record =
                serde_json::from_str(&line).map_err(|_| "Corrupt journal; preserve evidence")?;
            records.insert(r.id.clone(), r);
        }
        file.seek(SeekFrom::End(0))
            .map_err(|_| "Cannot seek journal")?;
        Ok(Self { file, records })
    }
    pub fn put(&mut self, r: Record) -> Result<()> {
        if !self.records.contains_key(&r.id) && self.records.len() >= 1024 {
            return Err("Operation capacity reached".into());
        }
        let mut data = serde_json::to_vec(&r).map_err(|_| "Invalid journal record")?;
        if data.len() > 2 * 1024 * 1024
            || self
                .file
                .metadata()
                .map_err(|_| "Cannot stat journal")?
                .len()
                + data.len() as u64
                > 64 * 1024 * 1024
        {
            return Err("Operation journal capacity reached".into());
        }
        data.push(b'\n');
        self.file
            .write_all(&data)
            .and_then(|_| self.file.sync_all())
            .map_err(|_| "Durable operation write failed")?;
        self.records.insert(r.id.clone(), r);
        Ok(())
    }
}
