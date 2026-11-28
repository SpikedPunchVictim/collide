---
id: ts-0012-ql
kind: task
status: ready
title: "Do not corrupt the data file on a crash"
owners: []
links: []
---

## Goal

If the process stops while saving, the data file can be left half written. Saving should either finish completely or
leave the previous file intact.
