---
title: GTK app shell columns need explicit hexpand
author: Namarak
date: 2026-12-13
branch: master
id: l-fce8af3f
scope: repo
status: active
src: agent
touches:
  - crates/liney-gtk/src/main.rs
---

## Decided
In crates/liney-gtk/src/main.rs build_main_page, set hexpand(false) on the rail and chat-list columns and true on the conversation column.

## Watch out
The app shell GtkBox gave the 82px rail 189px and the 314px chat list 427px because extra width was shared by every child; the conversation alone should absorb it. CSS size requests did not hold without this.
