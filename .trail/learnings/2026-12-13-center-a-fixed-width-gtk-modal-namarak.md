---
title: Center a fixed-width GTK modal with GtkCenterBox
author: Namarak
date: 2026-12-13
branch: master
id: l-2d6b0c08
scope: repo
status: active
src: agent
touches:
  - README.md
  - crates/liney-core/src/runtime.rs
  - crates/liney-core/src/session.rs
  - crates/liney-gtk/resources/style.css
  - crates/liney-gtk/src/main.rs
---

## Decided
In crates/liney-gtk/src/main.rs build_login_page, center the auth card with GtkCenterBox and keep it at 520px.

## Watch out
A vertical GtkBox allocated the card 920px even with halign Center, a 520px size request and hexpand false. GtkCenterBox gave it its natural 522px; without it the auth modal stretched across the window and clipped.
