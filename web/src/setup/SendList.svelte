<!-- The messages that a scene sends, or that the devices get at startup. -->
<script lang="ts">
  import Icon from "../Icon.svelte";
  import { type Send, list } from "../lib/config";
  import type { Desk } from "../lib/desk.svelte";
  import { preferences } from "../lib/prefs.svelte";
  import { isEmptySend } from "../lib/scenes";
  import { icon } from "../lib/studio";
  import SendEditor from "./SendEditor.svelte";

  interface Props {
    desk: Desk;
    sends: Send[];
    onsends: (sends: Send[], gesture?: string) => void;
  }
  const { desk, sends, onsends }: Props = $props();
  const w = $derived(preferences.words);
  const b = $derived(w.board);
  const outputs = $derived(desk.hardware.outputs ?? {});
  let open = $state<number | null>(null);

  const says = (value: number | boolean) =>
    typeof value === "boolean" ? (value ? w.on : w.off) : w.percent(Math.round(value * 100));
  function add() {
    const [first] = Object.keys(outputs);
    if (first === undefined) return;
    onsends([...sends, { to: first, channel: 1, program: 0 }]);
    open = sends.length;
  }
</script>

<div class="list">
  {#each sends as send, at (at)}
    {const names = $derived(list(send.to))}
    {const title = $derived(w.and(names))}
    <div class="send">
      <div class="head">
        <Icon name={icon(outputs[names[0] ?? ""] ?? { type: "" }, "midi")} />
        <span><b>{title}</b> {w.channel(send.channel)}</span>
        {#if open !== at}
          <button class="quiet" aria-label="{b.editSend} {title}" onclick={() => (open = at)}>
            {b.editSend}
          </button>
        {/if}
      </div>
      {#if open === at}
        <SendEditor
          {desk}
          {send}
          onsend={(send, gesture) =>
            onsends(sends.with(at, send), gesture && `send ${at} ${gesture}`)}
          ondone={() => (open = null)}
          ondrop={() => {
            open = null;
            onsends(sends.toSpliced(at, 1));
          }}
        />
      {:else}
        <div class="what">
          {#if send.bank !== undefined}
            <span>{b.bank} <code>{[send.bank].flat().join("/")}</code></span>
          {/if}
          {#if send.program !== undefined}
            <span>{w.messages.program} <code>{send.program}</code></span>
          {/if}
          {#each Object.entries(send.cc ?? {}) as [cc, value] (cc)}
            <span>{b.ccs[Number(cc)] ?? ""} <code>CC {cc} = {says(value)}</code></span>
          {/each}
          {#if isEmptySend(send)}<span class="wrong">{b.nothingYet}</span>{/if}
        </div>
      {/if}
      {#each names.filter((name) => outputs[name]?.type === "midi_din") as name (name)}
        <p class="small">{b.dinSend(name)}</p>
      {/each}
    </div>
  {/each}
  <button class="quiet" disabled={!Object.keys(outputs).length} onclick={add}>{b.addSend}</button>
</div>

<style>
  .list {
    width: 100%;
    margin-top: 8px;
  }

  .send {
    padding: 8px 0;
    border: solid var(--card-track);
    border-width: 1px 0;
  }

  .send + .send {
    border-top: 0;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    overflow-wrap: anywhere;
  }

  .head button {
    flex: none;
    margin-left: auto;
  }

  .what {
    padding-left: 34px;
    display: grid;
    gap: 4px;
  }

  .small {
    margin: 6px 0 0;
    padding-left: 34px;
  }

  .wrong {
    font-weight: 500;
    color: var(--bad);
  }
</style>
