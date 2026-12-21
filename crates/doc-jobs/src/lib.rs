//! doc-jobs: the job runner that replaces Celery for DOC's document path.
//!
//! * [`model`]: the legacy status strings and the failure result.
//! * [`store`], [`redis_store`], [`mem_store`]: the queue and job state, on Redis Streams or in memory.
//! * [`runner`]: claim, lease, retry with jittered backoff, stall recovery, graceful drain.
//! * [`pipeline`]: DOC's docx job as stages; [`seam`]: the docx writer's job and the process helpers; [`output`]: atomic placement.
//! * [`api`]: the HTTP routes. [`findings_summary`]: the summary of a findings file the STET and Passages pages read.

pub mod api;
pub mod blocking;
pub mod chapter_text;
pub mod direction;
pub mod findings_summary;
pub mod note_images;
pub mod oversized;
pub mod resource_fallback;
pub mod scheme_findings;
pub mod dispatch;
pub mod mem_store;
pub mod model;
pub mod output;
pub mod pipeline;
pub mod source_notes;
pub mod stale;
pub mod xml_chars;
pub mod redis_store;
pub mod retry;
pub mod runner;
pub mod seam;
pub mod store;
pub mod metrics;
pub mod docx_core;
pub mod html;
pub mod core_stage;
pub mod email;
pub mod limits;
pub mod config;
pub mod pdf;
pub mod titles;
pub mod clock;
