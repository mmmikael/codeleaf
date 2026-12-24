// The CodeMirror setup.

import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  bracketMatching,
  foldGutter,
  foldKeymap,
  HighlightStyle,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import { diff } from "@codemirror/merge";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type ChangeSpec, type Extension, type Text } from "@codemirror/state";
import {
  crosshairCursor,
  drawSelection,
  dropCursor,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  rectangularSelection,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";

import type { Indent } from "./text";

/** Parts of the setup that change while a file is open. */
export const parts = {
  language: new Compartment(),
  indent: new Compartment(),
  wrap: new Compartment(),
};

// Colours are CSS variables (see styles/app.css), so light and dark switch by themselves.
const highlighting = HighlightStyle.define([
  { tag: [t.keyword, t.operatorKeyword, t.modifier, t.controlKeyword], color: "var(--code-keyword)" },
  { tag: [t.string, t.special(t.string), t.regexp, t.escape], color: "var(--code-string)" },
  { tag: [t.number, t.bool, t.null, t.atom, t.unit, t.color], color: "var(--code-constant)" },
  { tag: [t.comment, t.meta, t.processingInstruction], color: "var(--code-comment)" },
  {
    tag: [t.function(t.variableName), t.function(t.propertyName), t.function(t.definition(t.variableName)), t.labelName],
    color: "var(--code-function)",
  },
  { tag: [t.typeName, t.className, t.namespace, t.macroName], color: "var(--code-type)" },
  { tag: [t.propertyName, t.attributeName], color: "var(--code-property)" },
  { tag: [t.tagName, t.angleBracket], color: "var(--code-tag)" },
  { tag: t.heading, color: "var(--code-property)", fontWeight: "600" },
  { tag: [t.link, t.url], color: "var(--code-string)" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "600" },
  { tag: t.strikethrough, textDecoration: "line-through" },
  { tag: t.inserted, color: "var(--code-tag)" },
  { tag: [t.deleted, t.invalid], color: "var(--code-invalid)" },
]);

export function indentExtension({ tabs, size }: Indent): Extension {
  return [EditorState.tabSize.of(size), indentUnit.of(tabs ? "\t" : " ".repeat(size))];
}

export function wrapExtension(wrap: boolean): Extension {
  return wrap ? EditorView.lineWrapping : [];
}

export interface EditorOptions {
  text: string;
  indent: Indent;
  wrap: boolean;
  readOnly: boolean;
  onupdate: (state: EditorState) => void;
}

export function editorState({ text, indent, wrap, readOnly, onupdate }: EditorOptions): EditorState {
  return EditorState.create({
    doc: text,
    extensions: [
      lineNumbers(),
      foldGutter(),
      highlightActiveLineGutter(),
      highlightSpecialChars(),
      history(),
      drawSelection(),
      dropCursor(),
      EditorState.allowMultipleSelections.of(true),
      EditorState.readOnly.of(readOnly),
      indentOnInput(),
      syntaxHighlighting(highlighting),
      bracketMatching(),
      closeBrackets(),
      rectangularSelection(),
      crosshairCursor(),
      highlightActiveLine(),
      highlightSelectionMatches(),
      search({ top: true }),
      keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, indentWithTab]),
      parts.language.of([]),
      parts.indent.of(indentExtension(indent)),
      parts.wrap.of(wrapExtension(wrap)),
      EditorView.updateListener.of((update) => {
        if (update.docChanged || update.selectionSet) onupdate(update.state);
      }),
    ],
  });
}

/**
 * The edits that turn `doc` into `text`. Applying only what differs keeps the
 * cursor, folds and scroll position where they were.
 */
export function minimalChanges(doc: Text, text: string): ChangeSpec[] {
  return diff(doc.toString(), text, { scanLimit: 500, timeout: 250 }).map((change) => ({
    from: change.fromA,
    to: change.toA,
    insert: text.slice(change.fromB, change.toB),
  }));
}
