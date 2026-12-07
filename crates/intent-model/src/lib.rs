//! Shared strongly-typed domain model for Intent v2.
//!
//! Enforces strict epistemic separation (`Authored`, `Derived`, `Observed`, `Decided`),
//! revision-pinned inputs, three-boundary freshness, durable counterexample findings,
//! and pluggable verification claims without untyped JSON value maps.

pub use intent_jcs::{Digest, JcsError};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

#[derive(Debug, thiserror::Error)]
pub enum IntentError {
    #[error("{0}")]
    InvalidInput(String),
    #[error("Conflict: {0}")]
    Conflict(String),
    #[error("Blocked: {0}")]
    Blocked(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("JCS error: {0}")]
    Jcs(#[from] JcsError),
    #[error("Git error: {0}")]
    Git(String),
    #[error("Tool error: {0}")]
    Tool(String),
}

impl IntentError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Blocked(_) | Self::Conflict(_) => 1,
            Self::InvalidInput(_)
            | Self::NotFound(_)
            | Self::Io(_)
            | Self::Json(_)
            | Self::Jcs(_)
            | Self::Git(_)
            | Self::Tool(_) => 2,
        }
    }
}

pub type Result<T> = std::result::Result<T, IntentError>;

macro_rules! id_newtype {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            pub fn new(v: impl Into<String>) -> Result<Self> {
                Self::try_from(v.into()).map_err(IntentError::InvalidInput)
            }
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl TryFrom<String> for $name {
            type Error = String;
            fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
                if value.trim().is_empty() {
                    Err(concat!(stringify!($name), " must not be empty").into())
                } else {
                    Ok(Self(value))
                }
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }
    };
}

id_newtype!(SubjectId);
id_newtype!(TargetId);
id_newtype!(ObligationId);
id_newtype!(CaseId);

// ---------------------------------------------------------------------------
// Contributors & Epistemic Origins
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContributorKind {
    Human,
    Agent,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contributor {
    pub id: String,
    pub kind: ContributorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpistemicOrigin {
    Authored,
    Derived,
    Observed,
    Decided,
}

// ---------------------------------------------------------------------------
// Declarative Workspace Configuration (`intent.toml`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    CargoTest,
    JunitXml,
    VitestJson,
    Unittest,
    IntentJson,
    ExitStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkRole {
    Implementation,
    Test,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactLink {
    pub role: LinkRole,
    pub subject: SubjectId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case: Option<CaseId>,
    pub path: String,
    pub line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetConfig {
    pub command: Vec<String>,
    #[serde(default = "default_cwd")]
    pub cwd: String,
    pub adapter: AdapterKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub junit_path: Option<String>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub artifacts: Vec<String>,
    #[serde(default)]
    pub bindings: BTreeMap<SubjectId, String>,
    #[serde(default)]
    pub links: Vec<ArtifactLink>,
}

fn default_cwd() -> String {
    ".".into()
}
fn default_timeout_ms() -> u64 {
    60_000
}
fn default_schema() -> String {
    "intent-config/2".into()
}
fn default_accepted_ref() -> String {
    "refs/heads/intent-accepted".into()
}
fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspacePolicy {
    #[serde(default = "default_accepted_ref")]
    pub accepted_ref: String,
    #[serde(default = "default_true")]
    pub require_review: bool,
    #[serde(default)]
    pub require_witness: bool,
    #[serde(default)]
    pub required_targets: Vec<TargetId>,
}

impl Default for WorkspacePolicy {
    fn default() -> Self {
        Self {
            accepted_ref: default_accepted_ref(),
            require_review: true,
            require_witness: false,
            required_targets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceConfig {
    #[serde(default = "default_schema")]
    pub schema: String,
    pub namespace: String,
    #[serde(default)]
    pub specs: Vec<String>,
    /// Optional locator (`path.allium#Kind:Name`) -> durable SubjectId mappings across renames.
    #[serde(default)]
    pub aliases: BTreeMap<String, SubjectId>,
    #[serde(default)]
    pub policy: WorkspacePolicy,
    #[serde(default)]
    pub targets: BTreeMap<TargetId, TargetConfig>,
}

// ---------------------------------------------------------------------------
// In-Process Allium Snapshot & Semantic Graph
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolchainProvenance {
    pub parser_version: String,
    pub parser_revision: String,
    pub lock_sha256: Digest,
    pub vendor_sha256: Digest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeclarationKind {
    Module,
    Entity,
    ExternalEntity,
    Value,
    Enum,
    Variant,
    Rule,
    Surface,
    Contract,
    Invariant,
    Config,
    Default,
    Actor,
    Use,
    Deferred,
    OpenQuestion,
}

impl DeclarationKind {
    /// Behavioral declarations eligible for direct selection, obligation coverage, and target bindings.
    /// Actors remain context-only and are reviewed through governing rules and surfaces.
    pub fn is_behavioral(&self) -> bool {
        matches!(
            self,
            Self::Entity
                | Self::Value
                | Self::Enum
                | Self::Variant
                | Self::Rule
                | Self::Surface
                | Self::Contract
                | Self::Invariant
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceAnchor {
    pub file: String,
    pub line: u32,
    pub column: u32,
    pub byte_start: usize,
    pub byte_end: usize,
    pub selector: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeaningStatus {
    Resolved,
    Unresolved,
    Conflicting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecDiagnostic {
    pub code: String,
    pub severity: SpecSeverity,
    pub message: String,
    pub file: String,
    pub line: u32,
    pub column: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependency_path: Vec<SubjectId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObligationOrigin {
    DeclarationReview,
    AlliumPlan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedObligation {
    pub id: ObligationId,
    pub origin: ObligationOrigin,
    pub category: String,
    pub description: String,
    pub derivation_hash: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarationInfo {
    pub id: SubjectId,
    pub locator: String,
    pub name: String,
    pub kind: DeclarationKind,
    pub behavioral: bool,
    pub source: SourceAnchor,
    /// Span-stripped RFC 8785 JCS digest of this declaration's normalized AST.
    pub own_hash: Digest,
    pub direct_dependencies: BTreeSet<SubjectId>,
    pub closure: BTreeSet<SubjectId>,
    /// RFC 8785 JCS digest of `BTreeMap<SubjectId, Digest>` over `closure` `own_hash` values.
    pub closure_hash: Digest,
    pub meaning: MeaningStatus,
    pub open_questions: Vec<String>,
    pub diagnostics: Vec<SpecDiagnostic>,
    pub obligations: Vec<PlannedObligation>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticEdge {
    pub from: SubjectId,
    pub to: SubjectId,
    pub relation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlliumSnapshot {
    pub toolchain: ToolchainProvenance,
    pub files: BTreeMap<String, Digest>,
    pub declarations: BTreeMap<SubjectId, DeclarationInfo>,
    pub relations: Vec<SemanticEdge>,
    pub module_diagnostics: Vec<SpecDiagnostic>,
    pub unlinked_spec_files: Vec<String>,
    pub fingerprint: Digest,
}

// ---------------------------------------------------------------------------
// Single Atomic Evidence Store (`intent-records/`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlobRef {
    pub digest: Digest,
    pub byte_length: u64,
    pub media_type: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordRef {
    pub id: String,
    pub revision: Digest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InputPinKind {
    SpecClosure,
    SpecOwn,
    TestFile,
    HelperFile,
    ImplementationFile,
    RunnerConfig,
    RecordRev,
    GitCommit,
    ToolBinary,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputPin {
    pub kind: InputPinKind,
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub digest: Digest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntentRelationship {
    pub behavior: SubjectId,
    pub outcome: SubjectId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<SubjectId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionData {
    pub intent: SubjectId,
    pub candidates: Vec<SubjectId>,
    pub selected: Option<SubjectId>,
    pub rationale: String,
    pub contributor: Contributor,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<IntentRelationship>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    Open,
    Resolved,
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionData {
    pub status: DecisionStatus,
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    pub choice: Option<String>,
    pub rationale: String,
    pub supplier: Contributor,
    #[serde(default)]
    pub human_required: bool,
    #[serde(default = "default_true")]
    pub blocking: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObligationMapping {
    pub subject: SubjectId,
    pub against_closure: Digest,
    pub obligation: ObligationId,
    pub case: CaseId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestBaselineData {
    pub target: TargetId,
    /// Closure hashes for all subjects covered by this baseline.
    pub subject_closures: BTreeMap<SubjectId, Digest>,
    pub cases: Vec<CaseId>,
    pub mappings: Vec<ObligationMapping>,
    pub test_files: BTreeMap<String, Digest>,
    #[serde(default)]
    pub helper_files: BTreeMap<String, Digest>,
    pub runner_digest: Digest,
    pub author: Contributor,
    pub rationale: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approved,
    ChangesRequested,
    HumanDecisionRequired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestReviewData {
    pub baseline: RecordRef,
    pub verdict: Verdict,
    pub author: Contributor,
    pub reviewer: Contributor,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expectations: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coverage_notes: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImplementationReviewData {
    pub verdict: Verdict,
    pub reviewer: Contributor,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resolved_findings: Vec<RecordRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    Succeeded,
    Failed,
    TimedOut,
    SpawnFailed,
    Cancelled,
    Malformed,
    NoTests,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseOutcome {
    Passed,
    Failed,
    Skipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestCounts {
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedCase {
    pub id: CaseId,
    pub outcome: CaseOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestObservationData {
    pub argv: Vec<String>,
    pub cwd: String,
    pub adapter: AdapterKind,
    pub timeout_ms: u64,
    pub started_at: String,
    pub ended_at: String,
    pub outcome: RunOutcome,
    pub exit_code: Option<i32>,
    pub counts: Option<TestCounts>,
    #[serde(default)]
    pub cases: Vec<ObservedCase>,
    pub stdout: BlobRef,
    pub stderr: BlobRef,
    pub coverage_verified: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaimOutcome {
    Accepted,
    Rejected,
    Inconclusive,
    Error,
}

/// Pluggable external verification evidence (`design/VERIFICATION_EVIDENCE.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerificationClaimData {
    pub method_name: String,
    pub method_version: String,
    pub claim_symbol: String,
    pub claim_file: String,
    pub against_closure: Digest,
    #[serde(default)]
    pub obligations: Vec<ObligationId>,
    #[serde(default)]
    pub assumptions: Vec<String>,
    pub outcome: ClaimOutcome,
    pub report_blob: BlobRef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Deferred,
    Resolved,
    Superseded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionKind {
    ImplementationCorrection,
    IntentChange,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindingDisposition {
    pub rationale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_kind: Option<ResolutionKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correcting_change: Option<InputPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision: Option<RecordRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor: Option<RecordRef>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindingData {
    pub status: FindingStatus,
    pub observed_closure: Digest,
    pub counterexample: String,
    pub blocking: bool,
    pub supplier: Contributor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disposition: Option<FindingDisposition>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WitnessVerdict {
    WitnessPass,
    Blocked,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoopReceiptData {
    pub slug: String,
    pub goal: String,
    pub mode: String,
    pub verdict: WitnessVerdict,
    pub workflow_revision: String,
    pub subject_closures: BTreeMap<SubjectId, Digest>,
    pub targets: Vec<TargetId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub witnessed_observations: BTreeSet<Digest>,
    pub ledger_blob: BlobRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace_blob: Option<BlobRef>,
    pub witness_blob: BlobRef,
    pub checks: BTreeMap<String, bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum RecordPayload {
    Selection(SelectionData),
    Decision(DecisionData),
    TestBaseline(TestBaselineData),
    TestReview(TestReviewData),
    ImplementationReview(ImplementationReviewData),
    TestObservation(TestObservationData),
    VerificationClaim(VerificationClaimData),
    Finding(FindingData),
    LoopReceipt(LoopReceiptData),
}

impl RecordPayload {
    pub fn origin(&self) -> EpistemicOrigin {
        match self {
            Self::TestBaseline(_) => EpistemicOrigin::Authored,
            Self::Selection(s) => {
                if s.selected.is_some() {
                    EpistemicOrigin::Decided
                } else {
                    EpistemicOrigin::Authored
                }
            }
            Self::Decision(_)
            | Self::TestReview(_)
            | Self::ImplementationReview(_)
            | Self::Finding(_) => EpistemicOrigin::Decided,
            Self::TestObservation(_) | Self::VerificationClaim(_) | Self::LoopReceipt(_) => {
                EpistemicOrigin::Observed
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsignedRecord {
    pub schema: String,
    pub id: String,
    pub predecessor: Option<Digest>,
    pub origin: EpistemicOrigin,
    pub subject: SubjectId,
    pub target: Option<TargetId>,
    #[serde(default)]
    pub inputs: Vec<InputPin>,
    #[serde(default)]
    pub evidence: Vec<RecordRef>,
    #[serde(default)]
    pub limits: Vec<String>,
    pub payload: RecordPayload,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordEnvelope {
    pub revision: Digest,
    pub content: UnsignedRecord,
}

impl RecordEnvelope {
    pub fn seal(content: UnsignedRecord) -> Result<Self> {
        let revision = intent_jcs::digest_of(&content)?;
        Ok(Self { revision, content })
    }

    pub fn verify(&self) -> Result<()> {
        let expected = intent_jcs::digest_of(&self.content)?;
        if expected != self.revision {
            return Err(IntentError::InvalidInput(format!(
                "Record {} revision mismatch: expected {}, got {}",
                self.content.id, expected, self.revision
            )));
        }
        if self.content.origin != self.content.payload.origin() {
            return Err(IntentError::InvalidInput(format!(
                "Record {} has forged epistemic origin {:?}",
                self.content.id, self.content.origin
            )));
        }
        Ok(())
    }

    pub fn reference(&self) -> RecordRef {
        RecordRef {
            id: self.content.id.clone(),
            revision: self.revision.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnsignedOperation {
    pub schema: String,
    pub parent: Option<Digest>,
    pub generation: u64,
    pub timestamp: String,
    pub action: String,
    pub actor: Contributor,
    pub published: Vec<RecordRef>,
    pub heads: BTreeMap<String, Digest>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoreOperation {
    pub id: Digest,
    pub op: UnsignedOperation,
}

// ---------------------------------------------------------------------------
// Readiness Gates, Support Matrix & Git Adoption
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Boundary {
    Discovery,
    Implementation,
    Adoption,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportState {
    Missing,
    Proposed,
    Stale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Missing,
    Approved,
    Stale,
    Adverse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservationState {
    Missing,
    Passed,
    Failed,
    Stale,
    Unverified,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupportRow {
    pub subject: SubjectId,
    pub obligation: ObligationId,
    pub origin: ObligationOrigin,
    pub target: TargetId,
    pub cases: Vec<CaseId>,
    pub mapping: SupportState,
    pub review: ReviewState,
    pub observation: ObservationState,
    pub passing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoverageSummary {
    pub planner_total: usize,
    pub planner_mapped: usize,
    pub planner_reviewed: usize,
    pub planner_passing: usize,
    pub declaration_total: usize,
    pub declaration_reviewed: usize,
    pub declaration_passing: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockerCode {
    NoBehaviorSelected,
    UnselectedChoice,
    SpecDiagnostic,
    OpenQuestion,
    OpenDecision,
    OpenFinding,
    MissingTarget,
    MissingMapping,
    StaleMapping,
    MissingReview,
    StaleReview,
    AdverseReview,
    MissingObservation,
    StaleObservation,
    FailedObservation,
    MissingWitness,
    StaleWitness,
    PolicyDecisionRequired,
    DirtyOrMismatchedCommit,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocker {
    pub code: BlockerCode,
    pub boundary: Boundary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<SubjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetId>,
    pub message: String,
    pub next_action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<SourceAnchor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdoptionKind {
    Policy,
    Implementation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcceptedBasis {
    pub schema: String,
    pub revision: u64,
    pub parent_basis: Option<Digest>,
    pub source_commit: String,
    pub kind: AdoptionKind,
    pub selections: BTreeMap<SubjectId, SubjectId>,
    pub subject_closures: BTreeMap<SubjectId, Digest>,
    pub targets: Vec<TargetId>,
    pub store_head: Digest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_receipt: Option<RecordRef>,
    pub reason: String,
    pub adopted_by: Contributor,
    pub adopted_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceAssessment {
    pub schema: String,
    pub namespace: String,
    pub spec_fingerprint: Digest,
    pub store_head: Option<Digest>,
    pub selections: Vec<SelectionData>,
    pub selected_subjects: BTreeSet<SubjectId>,
    pub active_closure: BTreeSet<SubjectId>,
    pub coverage: CoverageSummary,
    pub rows: Vec<SupportRow>,
    pub open_findings: Vec<RecordRef>,
    pub implementation_ready: bool,
    pub adoption_ready: bool,
    pub blockers: Vec<Blocker>,
    pub next_action: String,
    pub accepted: Option<AcceptedBasis>,
}
