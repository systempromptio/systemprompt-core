//! Unit tests for systemprompt-core-logging crate
//!
//! Tests cover:
//! - LogLevel parsing, display, and as_str methods
//! - LogEntry creation, builder pattern, and validation
//! - LogFilter construction and accessor methods
//! - LoggingError variants and display messages
//! - Startup mode state management
//! - RetentionPolicy and RetentionConfig configuration
//! - FieldVisitor and SpanContext field recording
//! - CLI theme types and styling
//! - Trace models for AI and MCP execution tracking

#![allow(clippy::all)]

#[cfg(test)]
mod export_capability;
#[cfg(test)]
mod extension;
#[cfg(test)]
mod layer;
#[cfg(test)]
mod layer_visitor_fields;
#[cfg(test)]
mod layer_visitor_values;
#[cfg(test)]
mod log_actor;
#[cfg(test)]
mod models;
#[cfg(test)]
mod otlp;
#[cfg(test)]
mod otlp_audit_spans;
#[cfg(test)]
mod repository;
#[cfg(test)]
mod sanitize_argv;
#[cfg(test)]
mod sanitize_values;
#[cfg(test)]
mod services;
#[cfg(test)]
mod trace_facts_queue;
