use crate::config::reject_if_symlink;
use intent_jcs::Digest;
use intent_model::{
    BlobRef, Contributor, IntentError, RecordEnvelope, RecordRef, Result, StoreOperation,
    UnsignedOperation, UnsignedRecord,
};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write as _};
use std::os::fd::AsRawFd as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const STORE_DIR: &str = "intent-records";

const OP_SCHEMA: &str = "intent-op/2";
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn write_synced_temp(dir: &Path, bytes: &[u8]) -> Result<TempFileGuard> {
    let pid = std::process::id();
    for _ in 0..64 {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = dir.join(format!(".intent-tmp.{pid}.{seq}"));
        match OpenOptions::new().write(true).create_new(true).open(&tmp_path) {
            Ok(mut file) => {
                let guard = TempFileGuard {
                    path: tmp_path,
                    armed: true,
                };
                file.write_all(bytes)?;
                file.sync_all()?;
                return Ok(guard);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(IntentError::Io(e)),
        }
    }
    Err(IntentError::Io(std::io::Error::new(
        ErrorKind::AlreadyExists,
        "Exhausted temporary filename attempts",
    )))
}

struct StoreLock {
    file: File,
}

impl StoreLock {
    fn acquire(store_dir: &Path) -> Result<Self> {
        let lock_path = store_dir.join(".lock");
        reject_if_symlink(&lock_path)?;

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)?;

        loop {
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) };
            if rc == 0 {
                return Ok(Self { file });
            }
            let err = std::io::Error::last_os_error();
            if err.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(IntentError::Io(err));
        }
    }
}

impl Drop for StoreLock {
    fn drop(&mut self) {
        loop {
            let rc = unsafe { libc::flock(self.file.as_raw_fd(), libc::LOCK_UN) };
            if rc == 0 {
                break;
            }
            let err = std::io::Error::last_os_error();
            if err.kind() != ErrorKind::Interrupted {
                break;
            }
        }
    }
}

fn reject_symlink_chain(root: &Path, parts: &[&str]) -> Result<PathBuf> {
    reject_if_symlink(root)?;
    let mut cur = root.to_path_buf();
    for part in parts {
        cur.push(part);
        reject_if_symlink(&cur)?;
    }
    Ok(cur)
}

fn is_real_dir(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Ok(m) if !m.file_type().is_symlink() && m.is_dir())
}

fn is_real_file(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path), Ok(m) if !m.file_type().is_symlink() && m.is_file())
}

pub(crate) fn atomic_write(dir: &Path, target: &Path, bytes: &[u8]) -> Result<()> {
    reject_if_symlink(target)?;
    let mut guard = write_synced_temp(dir, bytes)?;
    fs::rename(&guard.path, target)?;
    guard.armed = false;
    Ok(())
}

fn create_new_or_verify(dir: &Path, target: &Path, bytes: &[u8], kind: &str) -> Result<()> {
    reject_if_symlink(target)?;
    let guard = write_synced_temp(dir, bytes)?;
    match fs::hard_link(&guard.path, target) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            drop(guard);
            reject_if_symlink(target)?;
            let existing = fs::read(target)?;
            if existing != bytes {
                return Err(IntentError::InvalidInput(format!(
                    "Corrupt {kind} at {}: existing bytes do not match expected content",
                    target.display()
                )));
            }
            Ok(())
        }
        Err(e) => Err(IntentError::Io(e)),
    }
}

fn read_verified_operation(root: &Path, op_id: &Digest) -> Result<StoreOperation> {
    let filename = format!("{op_id}.json");
    let op_path = reject_symlink_chain(root, &[STORE_DIR, "ops", &filename])?;
    let bytes = match fs::read(&op_path) {
        Ok(b) => b,
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Err(IntentError::NotFound(format!(
                "Missing operation {op_id} at {}",
                op_path.display()
            )));
        }
        Err(e) => return Err(IntentError::Io(e)),
    };

    let op: StoreOperation = serde_json::from_slice(&bytes)?;
    if &op.id != op_id {
        return Err(IntentError::InvalidInput(format!(
            "Operation file {op_id} contains mismatched id {}",
            op.id
        )));
    }
    if op.op.schema != OP_SCHEMA {
        return Err(IntentError::InvalidInput(format!(
            "Operation {op_id} has unsupported schema '{}'",
            op.op.schema
        )));
    }
    let expected_id = intent_jcs::digest_of(&op.op)?;
    if expected_id != op.id {
        return Err(IntentError::InvalidInput(format!(
            "Operation {op_id} digest mismatch: expected {expected_id}, got {}",
            op.id
        )));
    }
    if op.op.generation == 0 {
        return Err(IntentError::InvalidInput(format!(
            "Operation {op_id} has invalid generation 0"
        )));
    }

    Ok(op)
}

#[derive(Debug, Clone)]
pub struct Store {
    root: PathBuf,
    head: Option<Digest>,
    generation: u64,
    heads: BTreeMap<String, Digest>,
}

impl Store {
    /// Initializes `<root>/intent-records/` idempotently and opens the store.
    pub fn init(root: &Path) -> Result<Self> {
        reject_if_symlink(root)?;
        match fs::symlink_metadata(root) {
            Ok(meta) if !meta.is_dir() => {
                return Err(IntentError::InvalidInput(format!(
                    "Store root is not a directory: {}",
                    root.display()
                )));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(IntentError::NotFound(format!(
                    "Workspace root does not exist: {}",
                    root.display()
                )));
            }
            Err(e) => return Err(IntentError::Io(e)),
        }

        let store_dir = reject_symlink_chain(root, &[STORE_DIR])?;
        fs::create_dir_all(&store_dir)?;
        for sub in ["ops", "records", "blobs"] {
            let sub_dir = reject_symlink_chain(root, &[STORE_DIR, sub])?;
            fs::create_dir_all(&sub_dir)?;
        }

        let _lock = StoreLock::acquire(&store_dir)?;
        let head_path = reject_symlink_chain(root, &[STORE_DIR, "HEAD"])?;
        if !head_path.exists() {
            atomic_write(&store_dir, &head_path, b"root\n")?;
        }
        drop(_lock);

        Self::open(root)
    }

    /// Opens an existing store at `<root>/intent-records/`, validating `HEAD` and its operation digest.
    pub fn open(root: &Path) -> Result<Self> {
        let store_dir = reject_symlink_chain(root, &[STORE_DIR])?;
        let _head_path = reject_symlink_chain(root, &[STORE_DIR, "HEAD"])?;
        for sub in ["ops", "records", "blobs"] {
            reject_symlink_chain(root, &[STORE_DIR, sub])?;
        }

        if !Self::is_initialized(root) {
            return Err(IntentError::NotFound(format!(
                "Store is not initialized at {}",
                store_dir.display()
            )));
        }

        let (head, generation, heads) = Self::load_state_from_disk(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            head,
            generation,
            heads,
        })
    }

    pub fn is_initialized(root: &Path) -> bool {
        let store_dir = root.join(STORE_DIR);
        is_real_dir(&store_dir)
            && is_real_file(&store_dir.join("HEAD"))
            && is_real_dir(&store_dir.join("ops"))
            && is_real_dir(&store_dir.join("records"))
            && is_real_dir(&store_dir.join("blobs"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn head(&self) -> Option<&Digest> {
        self.head.as_ref()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn heads_map(&self) -> &BTreeMap<String, Digest> {
        &self.heads
    }

    fn load_state_from_disk(root: &Path) -> Result<(Option<Digest>, u64, BTreeMap<String, Digest>)> {
        let head_path = reject_symlink_chain(root, &[STORE_DIR, "HEAD"])?;
        let raw_head = match fs::read_to_string(&head_path) {
            Ok(s) => s,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(IntentError::NotFound(format!(
                    "Missing HEAD at {}",
                    head_path.display()
                )));
            }
            Err(e) => return Err(IntentError::Io(e)),
        };

        let trimmed = raw_head.trim();
        if trimmed == "root" {
            return Ok((None, 0, BTreeMap::new()));
        }

        let op_id = Digest::parse(trimmed)?;
        let op = read_verified_operation(root, &op_id)?;
        Ok((Some(op.id), op.op.generation, op.op.heads))
    }

    /// Writes raw immutable bytes to `blobs/<sha256>` (or verifies byte equality if already present).
    pub fn put_blob(&self, bytes: &[u8], media_type: &str) -> Result<BlobRef> {
        if media_type.trim().is_empty() {
            return Err(IntentError::InvalidInput(
                "Blob media_type must not be empty".into(),
            ));
        }

        let digest = Digest::from_bytes(bytes);
        let blobs_dir = reject_symlink_chain(&self.root, &[STORE_DIR, "blobs"])?;
        let blob_path = reject_symlink_chain(&self.root, &[STORE_DIR, "blobs", digest.as_str()])?;
        create_new_or_verify(&blobs_dir, &blob_path, bytes, "blob")?;

        Ok(BlobRef {
            digest,
            byte_length: bytes.len() as u64,
            media_type: media_type.to_string(),
        })
    }

    /// Reads and SHA-256 verifies a blob from `blobs/<sha256>`.
    pub fn read_blob(&self, digest: &Digest) -> Result<Vec<u8>> {
        let blob_path = reject_symlink_chain(&self.root, &[STORE_DIR, "blobs", digest.as_str()])?;
        let bytes = match fs::read(&blob_path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(IntentError::NotFound(format!(
                    "Missing blob {digest} at {}",
                    blob_path.display()
                )));
            }
            Err(e) => return Err(IntentError::Io(e)),
        };

        let actual = Digest::from_bytes(&bytes);
        if &actual != digest {
            return Err(IntentError::InvalidInput(format!(
                "Corrupt blob {digest}: actual SHA-256 is {actual}"
            )));
        }

        Ok(bytes)
    }

    /// Reads and verifies `records/<rev>.json`, checking `id`, `revision`, and `RecordEnvelope::verify()`.
    pub fn get_record(&self, reference: &RecordRef) -> Result<RecordEnvelope> {
        let filename = format!("{}.json", reference.revision);
        let record_path = reject_symlink_chain(&self.root, &[STORE_DIR, "records", &filename])?;
        let bytes = match fs::read(&record_path) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(IntentError::NotFound(format!(
                    "Missing record {}@{} at {}",
                    reference.id,
                    reference.revision,
                    record_path.display()
                )));
            }
            Err(e) => return Err(IntentError::Io(e)),
        };

        let env: RecordEnvelope = serde_json::from_slice(&bytes)?;
        if env.content.id != reference.id {
            return Err(IntentError::InvalidInput(format!(
                "Record {} id mismatch: expected '{}', got '{}'",
                reference.revision, reference.id, env.content.id
            )));
        }
        if env.revision != reference.revision {
            return Err(IntentError::InvalidInput(format!(
                "Record {} revision mismatch: expected {}, got {}",
                reference.id, reference.revision, env.revision
            )));
        }
        env.verify()?;
        Ok(env)
    }

    pub fn head_record(&self, id: &str) -> Result<Option<RecordEnvelope>> {
        let Some(rev) = self.heads.get(id) else {
            return Ok(None);
        };
        let env = self.get_record(&RecordRef {
            id: id.to_string(),
            revision: rev.clone(),
        })?;
        Ok(Some(env))
    }

    /// Returns all current head records in deterministic order by record `id`.
    pub fn current_records(&self) -> Result<Vec<RecordEnvelope>> {
        let mut records = Vec::with_capacity(self.heads.len());
        for (id, rev) in &self.heads {
            records.push(self.get_record(&RecordRef {
                id: id.clone(),
                revision: rev.clone(),
            })?);
        }
        Ok(records)
    }

    /// Walks the `predecessor` chain of record `id` from newest to oldest.
    pub fn record_history(&self, id: &str) -> Result<Vec<RecordEnvelope>> {
        let mut history = Vec::new();
        let mut current = self.heads.get(id).cloned();
        let mut seen = HashSet::new();

        while let Some(rev) = current {
            if !seen.insert(rev.clone()) {
                return Err(IntentError::InvalidInput(format!(
                    "Cycle detected in record '{id}' history at {rev}"
                )));
            }
            let env = self.get_record(&RecordRef {
                id: id.to_string(),
                revision: rev,
            })?;
            current = env.content.predecessor.clone();
            history.push(env);
        }

        Ok(history)
    }

    /// Walks the operation `parent` chain from `HEAD` to `None`, verifying every
    /// `StoreOperation` JCS digest and strictly monotonic `generation`.
    pub fn all_operations(&self) -> Result<Vec<StoreOperation>> {
        let mut ops = Vec::new();
        let mut current = self.head.clone();
        let mut expected_gen = if current.is_some() {
            Some(self.generation)
        } else {
            None
        };
        let mut seen = HashSet::new();

        while let Some(op_id) = current {
            if !seen.insert(op_id.clone()) {
                return Err(IntentError::InvalidInput(format!(
                    "Cycle detected in operation history at {op_id}"
                )));
            }
            let op = read_verified_operation(&self.root, &op_id)?;
            if let Some(exp) = expected_gen {
                if op.op.generation != exp {
                    return Err(IntentError::InvalidInput(format!(
                        "Operation {} has non-monotonic generation {}: expected {}",
                        op.id, op.op.generation, exp
                    )));
                }
            }

            if op.op.parent.is_some() {
                expected_gen = Some(op.op.generation - 1);
            } else {
                if op.op.generation != 1 {
                    return Err(IntentError::InvalidInput(format!(
                        "Root operation {} has generation {}, expected 1",
                        op.id, op.op.generation
                    )));
                }
                expected_gen = None;
            }

            current = op.op.parent.clone();
            ops.push(op);
        }

        Ok(ops)
    }

    /// Atomically validates and publishes a batch of records under exclusive `flock`.
    pub fn publish_batch(
        &mut self,
        expected_head: Option<Option<&Digest>>,
        action: &str,
        actor: Contributor,
        records: Vec<UnsignedRecord>,
    ) -> Result<(StoreOperation, Vec<RecordEnvelope>)> {
        if records.is_empty() {
            return Err(IntentError::InvalidInput(
                "publish_batch requires at least one record".into(),
            ));
        }
        if action.trim().is_empty() {
            return Err(IntentError::InvalidInput(
                "publish_batch action must not be empty".into(),
            ));
        }
        if actor.id.trim().is_empty() {
            return Err(IntentError::InvalidInput(
                "publish_batch actor id must not be empty".into(),
            ));
        }

        let store_dir = reject_symlink_chain(&self.root, &[STORE_DIR])?;
        let ops_dir = reject_symlink_chain(&self.root, &[STORE_DIR, "ops"])?;
        let records_dir = reject_symlink_chain(&self.root, &[STORE_DIR, "records"])?;
        let head_path = reject_symlink_chain(&self.root, &[STORE_DIR, "HEAD"])?;

        let _lock = StoreLock::acquire(&store_dir)?;

        let (disk_head, disk_gen, disk_heads) = Self::load_state_from_disk(&self.root)?;
        if let Some(exp) = expected_head {
            if disk_head.as_ref() != exp {
                return Err(IntentError::Conflict(format!(
                    "HEAD mismatch: expected {:?}, actual {:?}",
                    exp, disk_head
                )));
            }
        }

        let mut batch_ids = HashSet::with_capacity(records.len());
        let mut sealed = Vec::with_capacity(records.len());
        let mut next_heads = disk_heads.clone();

        for rec in records {
            if rec.id.trim().is_empty() {
                return Err(IntentError::InvalidInput(
                    "Record id must not be empty".into(),
                ));
            }
            if !batch_ids.insert(rec.id.clone()) {
                return Err(IntentError::InvalidInput(format!(
                    "Duplicate record id '{}' in publish_batch",
                    rec.id
                )));
            }
            let expected_pred = disk_heads.get(&rec.id);
            if rec.predecessor.as_ref() != expected_pred {
                return Err(IntentError::Conflict(format!(
                    "Predecessor mismatch for record '{}': expected {:?}, got {:?}",
                    rec.id, expected_pred, rec.predecessor
                )));
            }
            let expected_origin = rec.payload.origin();
            if rec.origin != expected_origin {
                return Err(IntentError::InvalidInput(format!(
                    "Record '{}' has mismatched epistemic origin {:?}, expected {:?}",
                    rec.id, rec.origin, expected_origin
                )));
            }

            let env = RecordEnvelope::seal(rec)?;
            next_heads.insert(env.content.id.clone(), env.revision.clone());
            sealed.push(env);
        }

        for env in &sealed {
            let filename = format!("{}.json", env.revision);
            let record_path = reject_symlink_chain(&self.root, &[STORE_DIR, "records", &filename])?;
            let bytes = intent_jcs::canonical_bytes(env)?;
            create_new_or_verify(&records_dir, &record_path, &bytes, "record")?;
        }

        let published = sealed.iter().map(|env| env.reference()).collect();
        let unsigned_op = UnsignedOperation {
            schema: OP_SCHEMA.to_string(),
            parent: disk_head,
            generation: disk_gen + 1,
            timestamp: jiff::Timestamp::now().to_string(),
            action: action.to_string(),
            actor,
            published,
            heads: next_heads.clone(),
        };
        let op_id = intent_jcs::digest_of(&unsigned_op)?;
        let op = StoreOperation {
            id: op_id.clone(),
            op: unsigned_op,
        };

        let op_filename = format!("{op_id}.json");
        let op_path = reject_symlink_chain(&self.root, &[STORE_DIR, "ops", &op_filename])?;
        let op_bytes = intent_jcs::canonical_bytes(&op)?;
        create_new_or_verify(&ops_dir, &op_path, &op_bytes, "operation")?;

        let next_head_text = format!("{op_id}\n");
        atomic_write(&store_dir, &head_path, next_head_text.as_bytes())?;

        self.head = Some(op_id);
        self.generation = op.op.generation;
        self.heads = next_heads;

        Ok((op, sealed))
    }
}
