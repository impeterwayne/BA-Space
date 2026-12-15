# Writing Style — Use Cases in this Workspace

The base style is defined by `ba-global-rules` and `ba-markdown-formatting`. This file adds the Use-Case-specific habits.

## 1. `Hành động > Kết quả` cho bảng UI & Business Rules

In `Đặc tả giao diện` (`Mô tả tương tác`) and `Business Rules`, every item is one short line: condition / action `>` result.

- ✅ `Click button Save > Lưu ảnh vào Gallery và mở màn Result.`
- ❌ `Khi người dùng nhấn vào nút Save thì hệ thống sẽ tiến hành lưu ảnh…`

## 2. Strict Flow Definitions (`Basic` / `Alternative` / `Exceptional`) & One Actor per Row

Classify every flow strictly by whether it achieves the Use Case goal:
- **`Basic Flow`:** The primary Happy Case path users normally follow to **achieve the Use Case goal**.
- **`Alternative Flow`:** Branching paths / alternative options where the user and system take different steps to **still achieve the same Use Case goal**. Omit trivial 1-click actions or simple navigations already described in `Đặc tả giao diện`.
- **`Exceptional Flow`:** Error, blocked, missing-permission, or rejection scenarios where the Use Case **ends unsuccessfully (does NOT achieve the Use Case goal)**.
- **Separate tables per branch:** Always place each `AF-1`, `AF-2`, ... and each `EF-1`, `EF-2`, ... in its own independent table with a bold title (`**AF-1: ...**`, `**EF-1: ...**`) above it.

In `Basic Flow`, `Alternative Flow`, and `Exceptional Flow`, **never use `User / System`** and **never merge a user action and system processing/UI display onto the same `User` row with `>`**. Put what `User` does on a `User` row, and what `System` checks, processes, or displays on the next `System` row(s). For multi-step branches, number `AF-1.1`, `AF-1.2`, ... (anchor on `AF-1.1`) and omit `"Tại BF-X:"` prefixes.

- ✅ `BF-1 | User | Click button Edit.` → `BF-2 | System | Mở màn Select Photo.` → `BF-3 | User | Chọn 1 ảnh.` → `BF-4 | System | Mở Photo Editor.`
- ❌ `BF-1 | User | Chọn một thẻ pet > Hệ thống kiểm tra quyền Accessibility.`
- ❌ `AF-1 | User / System | Bấm Apply khi chưa có quyền > Mở popup Accessibility...`

## 3. UI names exactly as in the design

Backticks around the label in the UI table (`` `Save` ``, `` `Your Name` ``). Short labels, not descriptions (`Your Name`, not `Your Name Input Field`). No translation in parentheses.

## 4. Rules stay in Business Rules, one per row

Flows reference rules by link instead of restating them: `Nhập Your Name > Kiểm tra hợp lệ.` with `[BR-002](#br-002), [BR-003](#br-003)` in Note/References. If three conditions exist, write three rows.

## 5. No implementation details

No API, class, intent, SDK internals, Figma node ids, hex colors or pixel sizes. Describe the visible result.

## 6. Messages

Quote on-screen texts exactly as in the design, in their original language: `> Hiển thị error state ("You cannot enter more than 20 characters.")`. No text in the design → ask the PO; never invent one.

## 7. Numbering and anchors

| Item | Format | Anchor |
|---|---|---|
| Use Case | `UC-{MOD}-{NNN}` | `uc-{mod}-{nnn}` |
| Basic Flow step | `BF-1` | — |
| Alternative / Exceptional | `AF-1.1`, `AF-1.2` / `EF-1.1` (per Use Case) | `uc-{mod}-{nnn}-af-1` (on `.1`) |
| Business rule | `BR-{NNN}` (global numbering) | `br-{nnn}` |
| User Flow / Activity | `UF-{MOD}-{NNN}` / `ACT-{MOD}-{NNN}` | `uf-{mod}-{nnn}` / `act-{mod}-{nnn}` |

## 8. Most common mistakes

1. Several rules stacked in one cell with `<br>`.
2. UI clicks repeated in Business Rules.
3. A user action with no visible result.
4. if/else inside the Basic Flow.
5. Alternative / Exceptional Flow written as "Không có" instead of deleting the sub-section.
6. A Trigger like "User vào app" (too vague).
7. Post-condition written as an action instead of a resulting state.
8. One Use Case per screen.
