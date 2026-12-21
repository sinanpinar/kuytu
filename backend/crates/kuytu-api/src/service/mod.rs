//! Business rules (`service`).
//!
//! Routers translate HTTP, repositories query, and everything a rule depends on lives here.

pub mod account;
pub mod admin_user;
pub mod ads;
pub mod ads_network;
pub mod ai_generation;
pub mod analytics;
pub mod app_settings;
pub mod audit;
pub mod auth;
pub mod automation;
pub mod automation_rules;
pub mod banned_term;
pub mod cache;
pub mod challenge;
pub mod chapter;
pub mod earnings;
pub mod email;
pub mod integration_settings;
pub mod maintenance;
pub mod moderation;
pub mod order;
pub mod outbox;
pub mod pagination;
pub mod payment;
pub mod registration;
pub mod review;
pub mod service_accounts;
pub mod settings;
pub mod settings_registry;
pub mod social;
pub mod story;
pub mod subscription;
pub mod taxonomy;
pub mod user;
pub mod validation;
pub mod views;
pub mod wallet;
pub mod word_count;
