//! Content addressed immutable objects and a single atomic compare-and-swap head.
use super::types::*;
use crate::{util, IntentError, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, OpenOptions},
    io::Write,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
};

pub const RECORD_SCHEMA: &str = "intent-core-record/1";
pub const RESULT_SCHEMA: &str = "intent-core-result/1";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StoreHead {
    schema: String,
    root: String,
    project: Option<String>,
    pub generation: u64,
    predecessor: Option<String>,
    pub records: BTreeMap<String, String>,
    pub initial_identities: BTreeMap<String, IdentityBasis>,
}

pub(crate) struct Store {
    pub path: PathBuf,
    pub revision: String,
    pub head: StoreHead,
}

pub(crate) struct FileChange {
    pub path: PathBuf,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PendingPublication {
    project: String,
    before: BodyReference,
    after: BodyReference,
    previous: String,
    next: String,
}

pub(crate) struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

pub(crate) fn invalid(message: impl Into<String>) -> IntentError {
    IntentError::new("invalid_core", message)
}
pub(crate) fn conflict(message: impl Into<String>) -> IntentError {
    IntentError::new("core_conflict", message)
}
pub(crate) fn require(ok: bool, message: &str) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(invalid(message))
    }
}
pub(crate) fn nonempty(value: &str, name: &str) -> Result<()> {
    require(
        !value.trim().is_empty(),
        &format!("{name} must not be empty"),
    )
}
pub(crate) fn hash(value: &impl Serialize) -> Result<String> {
    Ok(util::sha256(&canonical(value)?))
}
pub(crate) fn canonical(value: &impl Serialize) -> Result<Vec<u8>> {
    Ok(util::canonical(&serde_json::to_value(value)?).into_bytes())
}
pub(crate) fn valid_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn unprotected_authority_path(path: &Path) -> Result<()> {
    let components: Vec<_> = path.components().collect();
    for (index, part) in components.iter().enumerate() {
        let Some(name) = part.as_os_str().to_str() else {
            continue;
        };
        if ![".git", ".intent", ".allium-loop", ".tools"]
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
        {
            continue;
        }
        // An existing managed Git worktree is a project workspace. Its owning
        // authority is established through Git/common-dir checks, never a name
        // alone or caller-provided metadata. Nested control paths stay reserved.
        let managed = if name == ".intent"
            && components
                .get(index + 1)
                .is_some_and(|c| c.as_os_str() == "worktrees")
            && components.get(index + 2).is_some()
        {
            (index + 2..components.len()).any(|last| {
                let workspace: PathBuf = components[..=last].iter().collect();
                workspace.join(".git").is_file()
                    && crate::work_execution::Authority::open(&workspace).is_ok_and(|authority| {
                        util::resolve(&workspace)
                            .is_ok_and(|root| authority.workspace(&root).is_ok())
                    })
            })
        } else {
            false
        };
        require(managed,"Core authority cannot use protected control directories (.git, .intent, .allium-loop, .tools)")?;
    }
    Ok(())
}

fn no_symlink(path: &Path) -> Result<()> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component);
        if let Ok(metadata) = fs::symlink_metadata(&current) {
            require(
                !metadata.file_type().is_symlink(),
                "Store destinations must not traverse symlinks",
            )?;
        }
    }
    Ok(())
}
fn directory(path: &Path) -> Result<()> {
    no_symlink(path)?;
    fs::create_dir_all(path)?;
    require(path.is_dir(), "Store destination is not a directory")
}

pub(crate) fn lock(path: &Path, wait: bool) -> Result<Lock> {
    no_symlink(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let flags = libc::LOCK_EX | if wait { 0 } else { libc::LOCK_NB };
    if unsafe { libc::flock(file.as_raw_fd(), flags) } != 0 {
        return Err(conflict(
            "Another operation owns this publication or invocation",
        ));
    }
    Ok(Lock(file))
}

fn immutable(path: &Path, bytes: &[u8]) -> Result<()> {
    no_symlink(path)?;
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => {
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => require(
            fs::read(path)? == bytes,
            "Immutable object bytes are corrupt or collided",
        ),
        Err(e) => Err(e.into()),
    }
}
fn atomic_head(path: &Path, revision: &str) -> Result<()> {
    let temporary = path.join(format!(".HEAD-{}", util::unique_id()));
    immutable(&temporary, revision.as_bytes())?;
    fs::rename(&temporary, path.join("HEAD"))?;
    File::open(path)?.sync_all()?;
    Ok(())
}

fn atomic_file(path: &Path, bytes: &[u8]) -> Result<()> {
    no_symlink(path)?;
    let parent = path
        .parent()
        .ok_or_else(|| invalid("Publication file has no parent"))?;
    let temporary = parent.join(format!(".intent-publication-{}", util::unique_id()));
    immutable(&temporary, bytes)?;
    fs::set_permissions(&temporary, fs::metadata(path)?.permissions())?;
    fs::rename(&temporary, path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

fn recover(path: &Path) -> Result<()> {
    let pending_path = path.join("pending-publication.json");
    if !pending_path.exists() {
        return Ok(());
    }
    no_symlink(&pending_path)?;
    let pending: PendingPublication = serde_json::from_slice(&fs::read(&pending_path)?)?;
    require(
        valid_digest(&pending.previous) && valid_digest(&pending.next),
        "Malformed interrupted publication",
    )?;
    let store = Store::load_unlocked(path)?;
    require(
        store.revision == pending.previous || store.revision == pending.next,
        "Interrupted publication does not match current head",
    )?;
    let context = store.context()?;
    let project = context.root.join(&pending.project);
    require(
        context.project.as_ref() == Some(&project)
            || project == context.root.join(crate::review::FILE),
        "Interrupted publication changed configured projection authority",
    )?;
    no_symlink(&project)?;
    let current = fs::read(&project)?;
    let before = store.body(&pending.before)?;
    let after = store.body(&pending.after)?;
    if store.revision == pending.next {
        require(
            current == after,
            "Committed identity publication has conflicting project bytes",
        )?;
    } else if current == after {
        let head = fs::read(path.join("heads").join(format!("{}.json", pending.next)))?;
        require(
            util::sha256(&head) == pending.next,
            "Interrupted publication has corrupt next head",
        )?;
        let next_head: StoreHead = serde_json::from_slice(&head)?;
        require(
            next_head.schema == "intent-core-store/1" && canonical(&next_head)? == head,
            "Interrupted publication has an invalid next head",
        )?;
        require(
            next_head.predecessor.as_deref() == Some(store.revision.as_str())
                && next_head.generation
                    == store
                        .head
                        .generation
                        .checked_add(1)
                        .ok_or_else(|| invalid("Store generation overflow"))?
                && next_head.root == store.head.root
                && next_head.project == store.head.project
                && next_head.initial_identities == store.head.initial_identities,
            "Interrupted publication changed its authority or predecessor",
        )?;
        let next_store = Store {
            path: path.to_path_buf(),
            revision: pending.next.clone(),
            head: next_head,
        };
        next_store.context()?;
        let mut seen = BTreeSet::new();
        for (id, revision) in &next_store.head.records {
            next_store.validate_history(
                &RecordReference {
                    id: id.clone(),
                    revision: revision.clone(),
                },
                &mut seen,
            )?;
        }
        let changed: Vec<_> = next_store
            .head
            .records
            .iter()
            .filter(|(id, revision)| store.head.records.get(*id) != Some(*revision))
            .collect();
        require(
            changed.len() == 1
                && store
                    .head
                    .records
                    .keys()
                    .all(|id| next_store.head.records.contains_key(id)),
            "Interrupted publication changed unexpected records",
        )?;
        let changed = next_store.record(&RecordReference {
            id: changed[0].0.clone(),
            revision: changed[0].1.clone(),
        })?;
        let intended = match &changed.content.payload {
            RecordData::Identity(data) => {
                context.project.as_ref() == Some(&project)
                    && next_store.body(&data.project_after)? == after
                    && next_store.body(&data.project_before)? == before
            }
            RecordData::GovernanceProjection(data) => {
                project == context.root.join(crate::review::FILE)
                    && next_store.body(&data.body)? == after
            }
            _ => false,
        };
        require(
            intended,
            "Interrupted publication record does not describe its exact projection",
        )?;
        atomic_head(path, &pending.next)?;
    } else {
        require(current==before,"Interrupted publication has conflicting project bytes; preserve it for explicit recovery")?;
    }
    fs::remove_file(pending_path)?;
    File::open(path)?.sync_all()?;
    Ok(())
}

impl Store {
    pub fn initialize(path: &Path, root: &Path, project: Option<&Path>) -> Result<Self> {
        unprotected_authority_path(path)?;
        unprotected_authority_path(root)?;
        let root = fs::canonicalize(root)?;
        unprotected_authority_path(&root)?;
        require(root.is_dir(), "Core root must be a directory")?;
        let path = util::resolve(path)?;
        unprotected_authority_path(&path)?;
        require(
            path != root,
            "The record store cannot replace the project root",
        )?;
        no_symlink(&path)?;
        if path.join("HEAD").exists() {
            Self::read_head(&path)?.context()?;
        }
        directory(&path)?;
        let _guard = lock(&path.join(".lock"), true)?;
        let root_locator = if path.parent() == Some(root.as_path()) {
            "..".into()
        } else {
            root.to_string_lossy().into_owned()
        };
        let project = project
            .map(|p| {
                let p = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    root.join(p)
                };
                fs::canonicalize(p)
            })
            .transpose()?;
        if let Some(p) = &project {
            require(
                p.starts_with(&root) && p.is_file(),
                "Project must be an existing file within root",
            )?;
        }
        let project = project.map(|p| {
            p.strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .into_owned()
        });
        if path.join("HEAD").exists() {
            recover(&path)?;
            let store = Self::load_unlocked(&path)?;
            require(
                store.context()?.root == root && store.head.project == project,
                "Cannot change initialized store authority",
            )?;
            return Ok(store);
        }
        for name in ["records", "heads", "bodies", "snapshots", "invocations"] {
            directory(&path.join(name))?;
        }
        let initial_identities = super::identity::capture_initial(&AuthorityContext {
            root: root.clone(),
            project: project.as_ref().map(|p| root.join(p)),
        })?;
        let head = StoreHead {
            schema: "intent-core-store/1".into(),
            root: root_locator,
            project,
            generation: 0,
            predecessor: None,
            records: BTreeMap::new(),
            initial_identities,
        };
        let revision = hash(&head)?;
        immutable(
            &path.join("heads").join(format!("{revision}.json")),
            &canonical(&head)?,
        )?;
        atomic_head(&path, &revision)?;
        Ok(Self {
            path,
            revision,
            head,
        })
    }

    /// Preflight authority locator without creating a lock or recovering/writing.
    pub(crate) fn read_context(path: &Path) -> Result<AuthorityContext> {
        unprotected_authority_path(path)?;
        let path = util::resolve(path)?;
        unprotected_authority_path(&path)?;
        no_symlink(&path)?;
        Self::read_head(&path)?.context()
    }

    pub fn load(path: &Path) -> Result<Self> {
        unprotected_authority_path(path)?;
        let path = util::resolve(path)?;
        unprotected_authority_path(&path)?;
        no_symlink(&path)?;
        require(
            path.join("HEAD").is_file(),
            "Initialize this core store first",
        )?;
        // Inspect persisted authority before even creating its coordination lock.
        Self::read_head(&path)?.context()?;
        let _guard = lock(&path.join(".lock"), true)?;
        recover(&path)?;
        Self::load_unlocked(&path)
    }

    fn read_head(path: &Path) -> Result<Self> {
        let path = path.to_path_buf();
        let revision = fs::read_to_string(path.join("HEAD")).map_err(|e| {
            invalid(format!(
                "Read core store HEAD: {e}; initialize this store first"
            ))
        })?;
        require(valid_digest(&revision), "Invalid store head identity")?;
        let bytes = fs::read(path.join("heads").join(format!("{revision}.json")))?;
        require(util::sha256(&bytes) == revision, "Corrupt store head")?;
        let head: StoreHead = serde_json::from_slice(&bytes)?;
        require(
            head.schema == "intent-core-store/1",
            "Unsupported store schema",
        )?;
        require(canonical(&head)? == bytes, "Noncanonical store head")?;
        Ok(Self {
            path,
            revision,
            head,
        })
    }

    fn load_unlocked(path: &Path) -> Result<Self> {
        let store = Self::read_head(path)?;
        store.context()?;
        let mut seen = BTreeSet::new();
        for (id, revision) in &store.head.records {
            store.validate_history(
                &RecordReference {
                    id: id.clone(),
                    revision: revision.clone(),
                },
                &mut seen,
            )?;
        }
        Ok(store)
    }

    pub fn context(&self) -> Result<AuthorityContext> {
        let locator = Path::new(&self.head.root);
        unprotected_authority_path(locator)?;
        let root = fs::canonicalize(if locator.is_absolute() {
            locator.to_path_buf()
        } else {
            self.path.join(locator)
        })?;
        unprotected_authority_path(&root)?;
        let project = self.head.project.as_ref().map(|p| root.join(p));
        Ok(AuthorityContext { root, project })
    }

    pub fn check_expected(&self, expected: Option<&str>) -> Result<()> {
        if expected.is_some_and(|e| e != self.revision) {
            Err(conflict("Expected store revision is not the current head"))
        } else {
            Ok(())
        }
    }

    pub fn record(&self, reference: &RecordReference) -> Result<Record> {
        require(
            valid_digest(&reference.revision),
            "Malformed record revision",
        )?;
        let bytes = fs::read(
            self.path
                .join("records")
                .join(format!("{}.json", reference.revision)),
        )?;
        require(
            util::sha256(&bytes) == reference.revision,
            "Corrupt immutable record",
        )?;
        let content: RecordContent = serde_json::from_slice(&bytes)?;
        require(
            canonical(&content)? == bytes,
            "Unknown or noncanonical record fields",
        )?;
        require(
            content.id == reference.id && content.schema == RECORD_SCHEMA,
            "Record identity or schema mismatch",
        )?;
        require(
            content.category == content.payload.category(),
            "Record category does not match typed payload",
        )?;
        Ok(Record {
            revision: reference.revision.clone(),
            publication: None,
            content,
        })
    }

    fn validate_history(
        &self,
        reference: &RecordReference,
        seen: &mut BTreeSet<String>,
    ) -> Result<()> {
        if !seen.insert(reference.revision.clone()) {
            return Ok(());
        }
        let record = self.record(reference)?;
        if let Some(previous) = &record.content.predecessor {
            self.validate_history(
                &RecordReference {
                    id: record.content.id.clone(),
                    revision: previous.clone(),
                },
                seen,
            )?;
        }
        for evidence in &record.content.evidence {
            self.validate_history(evidence, seen)?;
        }
        if let RecordData::SupportPlan(data) = &record.content.payload {
            self.body(&data.body)?;
        }
        if let RecordData::GovernanceProjection(data) = &record.content.payload {
            self.body(&data.body)?;
        }
        if let RecordData::Requirement(data) = &record.content.payload {
            for reference in &data.references {
                self.validate_history(reference, seen)?;
            }
        }
        if let RecordData::TestObservation(data) = &record.content.payload {
            self.body(&data.stdout)?;
            self.body(&data.stderr)?;
            if let Some(process) = &data.process {
                self.body(process)?;
            }
        }
        if let RecordData::ProcessRecovery(data) = &record.content.payload {
            self.validate_history(&data.observation, seen)?;
            let original = self.record(&data.observation)?;
            require(
                matches!(&original.content.payload, RecordData::TestObservation(d) if d.cessation == Cessation::Unknown),
                "Recovery must reference an uncertain observation",
            )?;
            require(
                original.content.subject == record.content.subject
                    && original.content.target == record.content.target,
                "Recovery scope differs from observation",
            )?;
            let body: serde_json::Value = serde_json::from_slice(&self.body(&data.process)?)?;
            require(
                body["schema"] == "intent-command-process-recovery/1"
                    && body["quiescent"].as_bool() == Some(data.quiescent),
                "Recovery evidence disagrees with result",
            )?;
            if body["method"] == "host_restart" {
                require(
                    data.contributor.kind == ContributorKind::Human
                        && body["same_host_attested"] == true
                        && body["full_os_restart_attested"] == true,
                    "Restart evidence requires a retained human attestation",
                )?;
                if data.quiescent {
                    require(
                        body["after_observation"] == true && body["changed_known_boot"] == true,
                        "Restart evidence does not establish a later boot",
                    )?;
                }
                if let RecordData::TestObservation(original_data) = &original.content.payload {
                    require(
                        body["original_ended_at"] == original_data.ended_at,
                        "Restart evidence differs from original observation time",
                    )?;
                }
            }
        }
        if let RecordData::Task(data) = &record.content.payload {
            if let Some(definition) = &data.work_definition {
                self.body(definition)?;
            }
            if let Some(completion) = &data.completion {
                if let Some(authority) = &completion.authority {
                    self.body(authority)?;
                }
            }
        }
        if let RecordData::PhaseResult(data) = &record.content.payload {
            self.body(&data.result)?;
            self.body(&data.result_schema)?;
        }
        if let RecordData::Identity(data) = &record.content.payload {
            self.body(&data.project_before)?;
            self.body(&data.project_after)?;
            match &data.basis {
                IdentitySupport::Initial { store_revision } => {
                    require(
                        valid_digest(store_revision),
                        "Malformed identity basis store revision",
                    )?;
                    let bytes = fs::read(
                        self.path
                            .join("heads")
                            .join(format!("{store_revision}.json")),
                    )?;
                    require(
                        util::sha256(&bytes) == *store_revision,
                        "Corrupt identity basis store revision",
                    )?;
                }
                IdentitySupport::Record { record } => self.validate_history(record, seen)?,
                IdentitySupport::Snapshot { snapshot } => {
                    self.body(snapshot)?;
                }
            }
        }
        Ok(())
    }

    pub fn head_record(&self, id: &str) -> Result<Option<Record>> {
        self.head
            .records
            .get(id)
            .map(|revision| {
                self.record(&RecordReference {
                    id: id.into(),
                    revision: revision.clone(),
                })
            })
            .transpose()
    }
    pub fn records(&self) -> Result<Vec<Record>> {
        self.head
            .records
            .iter()
            .map(|(id, revision)| {
                self.record(&RecordReference {
                    id: id.clone(),
                    revision: revision.clone(),
                })
            })
            .collect()
    }
    pub fn resolve(&self, selection: &RecordSelection) -> Result<Record> {
        match selection {
            RecordSelection::Id(id) => self
                .head_record(id)?
                .ok_or_else(|| invalid(format!("Unknown record {id}"))),
            RecordSelection::Exact(reference) => self.record(reference),
        }
    }
    pub fn evidence(&self, selections: &[RecordSelection]) -> Result<Vec<RecordReference>> {
        let mut references: Vec<_> = selections
            .iter()
            .map(|s| self.resolve(s).map(|r| r.reference()))
            .collect::<Result<_>>()?;
        references.sort();
        references.dedup();
        Ok(references)
    }
    pub fn current_head(&self, record: &Record) -> bool {
        self.head.records.get(&record.content.id) == Some(&record.revision)
    }

    pub fn introduced_after(
        &self,
        candidate: &RecordReference,
        anchor: &RecordReference,
    ) -> Result<bool> {
        let mut revision = Some(self.revision.clone());
        let mut candidate_generation = None;
        let mut anchor_generation = None;
        while let Some(current) = revision {
            let bytes = fs::read(self.path.join("heads").join(format!("{current}.json")))?;
            require(util::sha256(&bytes) == current, "Corrupt store history")?;
            let head: StoreHead = serde_json::from_slice(&bytes)?;
            if head.records.get(&candidate.id) == Some(&candidate.revision) {
                candidate_generation = Some(head.generation);
            }
            if head.records.get(&anchor.id) == Some(&anchor.revision) {
                anchor_generation = Some(head.generation);
            }
            revision = head.predecessor;
        }
        Ok(matches!((candidate_generation,anchor_generation),(Some(a),Some(b)) if a>b))
    }

    pub fn publication_sequence(&self, record: &RecordReference) -> Result<u64> {
        let mut cursor = Some(self.revision.clone());
        let mut sequence = None;
        while let Some(revision) = cursor {
            let bytes = fs::read(self.path.join("heads").join(format!("{revision}.json")))?;
            require(util::sha256(&bytes) == revision, "Corrupt store history")?;
            let head: StoreHead = serde_json::from_slice(&bytes)?;
            if head.records.get(&record.id) == Some(&record.revision) {
                sequence = Some(head.generation);
            }
            cursor = head.predecessor;
        }
        sequence.ok_or_else(|| invalid("Record is not retained in store history"))
    }

    pub fn put_body(&self, bytes: &[u8], media_type: &str) -> Result<BodyReference> {
        let reference = BodyReference {
            digest: util::sha256(bytes),
            byte_length: bytes.len() as u64,
            media_type: media_type.into(),
        };
        immutable(&self.path.join("bodies").join(&reference.digest), bytes)?;
        Ok(reference)
    }
    pub fn body_by_digest(&self, digest: &str) -> Result<Vec<u8>> {
        require(valid_digest(digest), "Malformed body digest")?;
        let bytes = fs::read(self.path.join("bodies").join(digest))?;
        require(util::sha256(&bytes) == digest, "Corrupt body digest")?;
        Ok(bytes)
    }
    pub fn body(&self, reference: &BodyReference) -> Result<Vec<u8>> {
        let bytes = self.body_by_digest(&reference.digest)?;
        require(
            bytes.len() as u64 == reference.byte_length,
            "Corrupt body byte length",
        )?;
        Ok(bytes)
    }

    pub fn publish(&self, content: RecordContent) -> Result<Record> {
        self.publish_with_file(content, None)
    }

    pub fn publish_with_file(
        &self,
        mut content: RecordContent,
        change: Option<FileChange>,
    ) -> Result<Record> {
        content.inputs.sort();
        content.inputs.dedup();
        content.evidence.sort();
        content.evidence.dedup();
        content.limits.sort();
        content.limits.dedup();
        nonempty(&content.id, "Record id")?;
        require(
            (content.id == "@review-governance")
                == matches!(content.payload, RecordData::GovernanceProjection(_)),
            "The reserved governance projection has one producing authority",
        )?;
        nonempty(&content.subject, "Subject")?;
        require(
            content.schema == RECORD_SCHEMA && content.category == content.payload.category(),
            "Invalid typed record content",
        )?;
        match (self.head.records.get(&content.id), &content.predecessor) {
            (None, None) => {}
            (Some(revision), Some(previous)) if previous == revision => {}
            _ => return Err(conflict("Record predecessor is not its current head")),
        }
        for reference in &content.evidence {
            self.record(reference)?;
        }
        let _guard = lock(&self.path.join(".lock"), true)?;
        require(
            !self.path.join("pending-publication.json").exists(),
            "Recover interrupted publication before writing",
        )?;
        require(
            fs::read_to_string(self.path.join("HEAD"))? == self.revision,
            "Store changed before publication; retry with current inputs",
        )?;
        let revision = hash(&content)?;
        immutable(
            &self.path.join("records").join(format!("{revision}.json")),
            &canonical(&content)?,
        )?;
        let mut next = self.head.clone();
        next.generation = next
            .generation
            .checked_add(1)
            .ok_or_else(|| invalid("Store generation overflow"))?;
        next.predecessor = Some(self.revision.clone());
        next.records.insert(content.id.clone(), revision.clone());
        let head_revision = hash(&next)?;
        immutable(
            &self
                .path
                .join("heads")
                .join(format!("{head_revision}.json")),
            &canonical(&next)?,
        )?;
        if let Some(change) = change {
            let context = self.context()?;
            require(
                context.project.as_ref() == Some(&change.path)
                    || change.path == context.root.join(crate::review::FILE),
                "Only configured project and governance projections may be atomically repaired",
            )?;
            require(
                fs::read(&change.path)? == change.before,
                "Project changed before identity publication",
            )?;
            let before = self.put_body(&change.before, "application/json")?;
            let after = self.put_body(&change.after, "application/json")?;
            let pending = PendingPublication {
                project: change
                    .path
                    .strip_prefix(&context.root)
                    .map_err(|_| invalid("Project leaves root"))?
                    .to_string_lossy()
                    .into_owned(),
                before,
                after,
                previous: self.revision.clone(),
                next: head_revision.clone(),
            };
            immutable(
                &self.path.join("pending-publication.json"),
                &canonical(&pending)?,
            )?;
            File::open(&self.path)?.sync_all()?;
            if let Err(error) = atomic_file(&change.path, &change.after) {
                recover(&self.path)?;
                return Err(error);
            }
            atomic_head(&self.path, &head_revision)?;
            fs::remove_file(self.path.join("pending-publication.json"))?;
            File::open(&self.path)?.sync_all()?;
        } else {
            atomic_head(&self.path, &head_revision)?;
        }
        Ok(Record {
            revision,
            content,
            publication: Some(head_revision),
        })
    }

    pub fn response(&self, record: Record) -> Result<serde_json::Value> {
        Ok(
            serde_json::json!({"schema":RESULT_SCHEMA,"store_revision":record.publication.clone().unwrap_or(self.revision.clone()),"record":record}),
        )
    }
    pub fn put_snapshot(&self, id: &str, bytes: &[u8]) -> Result<()> {
        require(
            valid_digest(id) && util::sha256(bytes) == id,
            "Invalid snapshot identity",
        )?;
        immutable(
            &self.path.join("snapshots").join(format!("{id}.json")),
            bytes,
        )
    }
    pub fn snapshot_bytes(&self, id: &str) -> Result<Vec<u8>> {
        require(valid_digest(id), "Malformed snapshot identity")?;
        let bytes = fs::read(self.path.join("snapshots").join(format!("{id}.json")))?;
        require(util::sha256(&bytes) == id, "Corrupt snapshot")?;
        Ok(bytes)
    }
}
