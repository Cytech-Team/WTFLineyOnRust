---
title: Center a fixed-size GTK modal with an overlay scroller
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
In crates/liney-gtk/src/main.rs build_login_page, keep the auth card at 520x621 and center it with GtkOverlay: a full-size backdrop is the child, and the card sits in a ScrolledWindow with propagate_natural_height and max_content_height 720, valign Center.

## Tried and ruled out
A vertical GtkBox gave the card the full page width (920px) despite halign Center and a 520px request. GtkCenterBox fixed the width but kept the card top-aligned and let it fill the page height.

## Watch out
GtkStack is homogeneous by default: hidden pages make the visible one as tall as the largest, which inflated the auth card. Set vhomogeneous(false) and hhomogeneous(false) on the stack.
