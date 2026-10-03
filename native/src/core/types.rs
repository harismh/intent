//! Validated values at the evidence authority boundary.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct AuthorityContext {
    pub root: PathBuf,
    pub project: Option<PathBuf>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DependencyPrecision {
    Conservative,
    Resolved,
    Unresolved,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum InputKind {
    Definition,
    Test,
    Helper,
    Implementation,
    Target,
    Runner,
    Configuration,
    Tool,
    Requirement,
    Decision,
    Source,
    Navigation,
    Candidate,
    AcceptedBasis,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct RetainedInput {
    pub kind: InputKind,
    pub key: String,
    pub path: Option<String>,
    pub digest: String,
    pub resolver: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InputSelection {
    pub kind: InputKind,
    pub key: String,
    pub path: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct RecordReference {
    pub id: String,
    pub revision: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(untagged)]
pub enum RecordSelection {
    Id(String),
    Exact(RecordReference),
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(deny_unknown_fields)]
pub struct SubjectTarget {
    pub subject: String,
    pub target: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BodyReference {
    pub digest: String,
    pub byte_length: u64,
    pub media_type: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Authored,
    Derived,
    Observed,
    Decided,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ContributorKind {
    Human,
    Agent,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Contributor {
    pub id: String,
    pub kind: ContributorKind,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RequirementData {
    pub summary: String,
    pub references: Vec<RecordReference>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relationships: Vec<IntentRelationship>,
}

/// All behavioral meaning stays in the referenced Allium declarations. A
/// requirement record explains the human judgment relating those declarations.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IntentRelationship {
    pub behavior: crate::traceability::SubjectId,
    pub outcome: crate::traceability::SubjectId,
    #[serde(default)]
    pub assumptions: Vec<crate::traceability::SubjectId>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct QuestionData {
    pub question: String,
    pub blocking: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStatus {
    Open,
    Resolved,
    Deferred,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionData {
    pub status: DecisionStatus,
    pub question: String,
    pub rationale: String,
    pub supplier: Contributor,
    pub choice: Option<String>,
    #[serde(default)]
    pub human_required: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Approved,
    ChangesRequested,
    HumanDecisionRequired,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewCriterion {
    pub name: String,
    pub result: String,
    pub evidence: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TestReviewData {
    pub verdict: Verdict,
    pub author: Contributor,
    pub reviewer: Contributor,
    pub criteria: Vec<ReviewCriterion>,
    pub baseline: String,
    pub summary: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ImplementationReviewData {
    pub verdict: Verdict,
    pub reviewer: Contributor,
    pub summary: String,
    #[serde(default)]
    pub resolved_findings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Adapter {
    ExitStatus,
    Unittest,
    Cargo,
    IntentJson,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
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

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Cessation {
    Proven,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestCounts {
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub total: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCase {
    pub id: String,
    pub outcome: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ObservationData {
    pub argv: Vec<String>,
    pub cwd: String,
    pub timeout_ms: u64,
    pub adapter: Adapter,
    pub started_at: String,
    pub ended_at: String,
    pub outcome: RunOutcome,
    pub exit_code: Option<i32>,
    pub tests: Option<TestCounts>,
    pub stdout: BodyReference,
    pub stderr: BodyReference,
    pub cessation: Cessation,
    #[serde(default)]
    pub cases: Vec<NativeCase>,
    pub process: Option<BodyReference>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessRecoveryData {
    pub observation: RecordReference,
    pub checked_at: String,
    pub contributor: Contributor,
    pub reason: String,
    pub quiescent: bool,
    pub process: BodyReference,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Deferred,
    Resolved,
    Superseded,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionKind {
    ImplementationCorrection,
    IntentChange,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FindingDisposition {
    pub reason: String,
    pub resolution_kind: Option<ResolutionKind>,
    pub correcting_change: Option<RetainedInput>,
    pub decision: Option<RecordReference>,
    pub successor: Option<RecordReference>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FindingData {
    pub status: FindingStatus,
    pub observed_revision: String,
    pub counterexample: String,
    pub blocking: bool,
    pub disposition: Option<FindingDisposition>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaskPurpose {
    Delivery,
    Review,
    Elicitation,
    Experiment,
}
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Open,
    Completed,
    Cancelled,
}
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CompletionKind {
    Adoption,
    ReviewVerdict,
    Decision,
    Question,
    Observation,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCompletion {
    pub kind: CompletionKind,
    pub deliverable: RecordReference,
    pub limits: Vec<String>,
    pub authority: Option<BodyReference>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TaskData {
    pub purpose: TaskPurpose,
    pub status: TaskStatus,
    pub requirements: Vec<RecordReference>,
    pub findings: Vec<RecordReference>,
    pub dependencies: Vec<RecordReference>,
    pub work_id: Option<String>,
    pub work_definition: Option<BodyReference>,
    pub completion: Option<TaskCompletion>,
    pub cancellation_reason: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum PhaseKind {
    Distill,
    Tend,
    Propagate,
    Weed,
    Witness,
}
impl PhaseKind {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Distill => "distill",
            Self::Tend => "tend",
            Self::Propagate => "propagate",
            Self::Weed => "weed",
            Self::Witness => "witness",
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub enum LoopMode {
    #[serde(rename = "spec-first")]
    SpecFirst,
    #[serde(rename = "code-first")]
    CodeFirst,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PhaseData {
    pub run_id: String,
    pub goal: String,
    pub mode: LoopMode,
    pub tick: u64,
    pub phase: PhaseKind,
    pub reason: String,
    pub result: BodyReference,
    pub result_schema: BodyReference,
    pub provenance: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IdentityBasis {
    pub locator: String,
    pub definition: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum IdentitySupport {
    Initial { store_revision: String },
    Record { record: RecordReference },
    Snapshot { snapshot: BodyReference },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityData {
    pub basis: IdentitySupport,
    pub old_locator: String,
    pub new_locator: String,
    pub definition: String,
    pub project_before: BodyReference,
    pub project_after: BodyReference,
}

/// Producer-owned immutable mapping/navigation plan. Approval remains separate.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SupportPlanData {
    pub body: BodyReference,
}

/// Producer-only compatibility projection. Its body is validated by the retained
/// review wire adapter; callers cannot author this payload through `record`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GovernanceProjectionData {
    pub body: BodyReference,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum RecordData {
    /// Producer-owned navigation/mapping artifact; never a semantic approval.
    SupportPlan(SupportPlanData),
    GovernanceProjection(GovernanceProjectionData),
    Requirement(RequirementData),
    Question(QuestionData),
    Decision(DecisionData),
    TestReview(TestReviewData),
    ImplementationReview(ImplementationReviewData),
    TestObservation(ObservationData),
    ProcessRecovery(ProcessRecoveryData),
    Finding(FindingData),
    Task(TaskData),
    PhaseResult(PhaseData),
    Identity(IdentityData),
}

impl RecordData {
    pub fn category(&self) -> Category {
        match self {
            Self::Requirement(_) | Self::Question(_) | Self::Task(_) => Category::Authored,
            Self::Decision(_)
            | Self::TestReview(_)
            | Self::ImplementationReview(_)
            | Self::Finding(_) => Category::Decided,
            Self::TestObservation(_) | Self::PhaseResult(_) | Self::ProcessRecovery(_) => {
                Category::Observed
            }
            Self::Identity(_) | Self::GovernanceProjection(_) | Self::SupportPlan(_) => {
                Category::Derived
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RecordContent {
    pub schema: String,
    pub id: String,
    pub predecessor: Option<String>,
    pub category: Category,
    pub subject: String,
    pub target: Option<String>,
    pub inputs: Vec<RetainedInput>,
    pub evidence: Vec<RecordReference>,
    pub limits: Vec<String>,
    #[serde(flatten)]
    pub payload: RecordData,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Record {
    pub revision: String,
    #[serde(skip)]
    pub publication: Option<String>,
    #[serde(flatten)]
    pub content: RecordContent,
}

impl Record {
    pub fn reference(&self) -> RecordReference {
        RecordReference {
            id: self.content.id.clone(),
            revision: self.revision.clone(),
        }
    }
    pub fn pair(&self) -> SubjectTarget {
        SubjectTarget {
            subject: self.content.subject.clone(),
            target: self.content.target.clone(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
pub struct DependencyChange {
    pub kind: InputKind,
    pub key: String,
    pub expected_digest: Option<String>,
    pub current_digest: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    Missing,
    Stale,
    Contradicted,
    Unresolved,
    Invalid,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub subject: String,
    pub target: Option<String>,
    pub record: Option<RecordReference>,
    pub input: Option<RetainedInput>,
    pub expected_digest: Option<String>,
    pub current_digest: Option<String>,
    pub explanation: String,
    pub next_action: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FindingBlock {
    pub record: RecordReference,
    pub subject: String,
    pub target: Option<String>,
    pub status: FindingStatus,
    pub blocking: bool,
    pub diagnostic: Diagnostic,
}
