<script lang="ts">
  import { languages } from "../lib/languages";
  import type { Eol, Indent } from "../lib/text";

  let {
    line,
    column,
    selected,
    indent,
    eol,
    language,
    onindent,
    oneol,
    onlanguage,
  }: {
    line: number;
    column: number;
    /** Characters selected. */
    selected: number;
    indent: Indent;
    eol: Eol;
    language: string | null;
    onindent: (indent: Indent) => void;
    oneol: (eol: Eol) => void;
    onlanguage: (name: string | null) => void;
  } = $props();

  const INDENTS: [string, string][] = [
    ["s2", "2 Spaces"],
    ["s4", "4 Spaces"],
    ["s8", "8 Spaces"],
    ["t4", "Tabs"],
  ];
</script>

<footer class="status-bar">
  <span class="position">
    Line {line}, Column {column}{#if selected}&ensp;({selected} selected){/if}
  </span>
  <select
    aria-label="Indentation"
    value={(indent.tabs ? "t" : "s") + indent.size}
    onchange={(event) => {
      const value = event.currentTarget.value;
      onindent({ tabs: value[0] === "t", size: Number(value.slice(1)) });
    }}
  >
    {#each INDENTS as [value, label] (value)}<option {value}>{label}</option>{/each}
  </select>
  <select
    aria-label="Line endings"
    value={eol}
    onchange={(event) => oneol(event.currentTarget.value as Eol)}
  >
    <option value={"\n"}>LF</option>
    <option value={"\r\n"}>CRLF</option>
  </select>
  <select
    aria-label="Language"
    value={language ?? ""}
    onchange={(event) => onlanguage(event.currentTarget.value || null)}
  >
    <option value="">Plain Text</option>
    {#each languages as { name } (name)}<option value={name}>{name}</option>{/each}
  </select>
</footer>

<style>
  .status-bar {
    flex: none;
    height: 26px;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 12px;
    border-top: 1px solid var(--hairline);
    font-size: 11px;
    color: var(--text-secondary);
  }

  .position {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-variant-numeric: tabular-nums;
  }

  select {
    appearance: none;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    padding: 2px 4px;
    border-radius: 4px;
    text-align: right;
    text-align-last: right;
    field-sizing: content;
  }

  select:hover {
    background: var(--hover);
    color: var(--text);
  }
</style>
