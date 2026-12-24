// SPDX-License-Identifier: LGPL-3.0-or-later
// Copyright (C) 2026 Julian Corbet

//! The programs of cmlf: [`apply`] declares the filing rule on every mailbox, [`rulegen`] renders the two
//! generated scripts from their sender tables.

#![forbid(unsafe_code)]

pub mod apply;
pub mod py;
pub mod rulegen;
