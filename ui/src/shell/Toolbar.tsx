// The toolbar row under the title block: the layout picker, then the grid's
// filters and grouping (which the grid puts in `slot`), then the Gantt's zoom,
// the view toggles and Add activity. One quiet row; the only bold colour in
// the frame is the status bar's Apply.

import { useState } from "react";

import type { Leveling } from "../api";
import { type Action, type Registry, describeKey } from "../commands";
import type { ZoomChoice } from "../gantt/time";
import { ToolPopover } from "../grid/ToolPopover";
import { Icon, type IconName } from "./icons";

/** The zoom choices the toolbar offers: a name for each scale, by its bottom tier. */
export const ZOOM_CHOICES: readonly { label: string; zoom: ZoomChoice }[] = [
  { label: "Week", zoom: 3 },
  { label: "Month", zoom: 2 },
  { label: "Quarter", zoom: 0 },
  { label: "Fit", zoom: "fit" },
];

/** The leveling choices, in the leveling picker's menu, with the command that chooses each. */
export const LEVELING_CHOICES: readonly { leveling: Leveling; label: string; detail: string }[] = [
  { leveling: "off", label: "No leveling", detail: "Plain CPM dates" },
  { leveling: "resource_limited", label: "Resource-limited", detail: "Keep every resource within its limit" },
  { leveling: "time_limited", label: "Time-limited", detail: "Keep work within its float" },
];

/** What the leveling picker's button says. */
export function levelingLabel(leveling: Leveling): string {
  return leveling === "off" ? "Leveling off" : `Leveled: ${leveling === "time_limited" ? "time-limited" : "resource-limited"}`;
}

/** The layout commands, in the picker's menu. */
const LAYOUT_ITEMS = [
  { id: "layout.open", label: "Open layout…" },
  { id: "layout.save", label: "Save layout" },
  { id: "layout.save-as", label: "Save layout as…" },
  { id: "layout.delete", label: "Delete layout…" },
];

export function Toolbar({
  registry,
  mac,
  layout,
  zoom,
  onZoom,
  toggles,
  onSlot,
  onAdd,
  leveling = "off",
  onLeveling,
  idle = false,
}: {
  registry: Registry;
  mac: boolean;
  /** The layout open, or null for none. */
  layout: string | null;
  zoom: ZoomChoice;
  onZoom: (zoom: ZoomChoice) => void;
  /** The view toggles: each runs a command, shown pressed while what it shows is on. */
  toggles: readonly { command: string; icon: IconName; pressed: boolean; onToggle?: () => void }[];
  /** Hears the element the grid's filters and grouping go in. */
  onSlot: (slot: HTMLDivElement | null) => void;
  /** Adds an activity; until it's given, the button is hidden. */
  onAdd?: (() => void) | undefined;
  /** The leveling shown (docs/rules/TF-043-resource-leveling.md). */
  leveling?: Leveling;
  /** Chooses a leveling; until it's given, the picker is hidden. */
  onLeveling?: ((leveling: Leveling) => void) | undefined;
  /** No schedule is open: what works on one is disabled. */
  idle?: boolean;
}) {
  const [picking, setPicking] = useState(false);
  const [levelPicking, setLevelPicking] = useState(false);
  const action = (id: string) => registry.inOrder().find((a) => a.id === id);
  const levelKey = action("level.resource")?.keys[0];
  // From `idle` as this render has it, which the registry's gate catches up with after it.
  const runs = (found: Action) => (found.anytime === true || !idle) && (found.enabled?.() ?? true);
  const run = (id: string) => {
    const found = action(id);
    if (found && runs(found)) found.run();
  };
  return (
    <div className="toolbar">
      <ToolPopover
        label={
          <>
            <Icon name="table" size={15} />
            <span className="layout-name">{layout ?? "All activities"}</span>
            <Icon name="down" size={13} />
          </>
        }
        name={`Layout: ${layout ?? "none"}`}
        role="menu"
        open={picking && !idle}
        onOpen={setPicking}
        disabled={idle}
      >
        {LAYOUT_ITEMS.map(({ id, label }) => (
          <button
            key={id}
            type="button"
            role="menuitem"
            className="tool-item"
            onClick={() => {
              setPicking(false);
              run(id);
            }}
          >
            {label}
          </button>
        ))}
      </ToolPopover>
      <span className="tool-sep" aria-hidden="true" />
      <div className="toolbar-grid" ref={onSlot} inert={idle} aria-disabled={idle || undefined} />
      <div className="toolbar-end">
        {onLeveling && (
          <ToolPopover
            disabled={idle}
            label={
              <>
                <Icon name="level" size={15} />
                <span className="tool-words">{levelingLabel(leveling)}</span>
                <Icon name="down" size={13} />
              </>
            }
            name={`Resource leveling: ${levelingLabel(leveling)}`}
            title={levelKey ? `Resource leveling (${describeKey(levelKey, mac)} turns resource-limited leveling on or off)` : "Resource leveling"}
            role="menu"
            open={levelPicking}
            onOpen={setLevelPicking}
            pressed={leveling !== "off"}
          >
            {LEVELING_CHOICES.map((choice) => (
              <button
                key={choice.leveling}
                type="button"
                role="menuitemradio"
                aria-checked={leveling === choice.leveling}
                className="tool-item level-item"
                onClick={() => {
                  setLevelPicking(false);
                  onLeveling(choice.leveling);
                }}
              >
                <span className="level-choice">{choice.label}</span>
                <span className="level-detail">{choice.detail}</span>
              </button>
            ))}
          </ToolPopover>
        )}
        <div className="segmented" role="radiogroup" aria-label="Zoom">
          {ZOOM_CHOICES.map((choice) => (
            <button
              key={choice.label}
              type="button"
              role="radio"
              aria-checked={zoom === choice.zoom}
              disabled={idle}
              onClick={() => onZoom(choice.zoom)}
            >
              {choice.label}
            </button>
          ))}
        </div>
        {toggles.map(({ command, icon, pressed, onToggle }) => {
          const found = action(command);
          if (!found) return null;
          const name = found.label ?? found.name;
          const key = found.keys[0];
          return (
            <button
              key={command}
              type="button"
              className="tool-toggle"
              aria-label={name}
              aria-pressed={pressed}
              aria-keyshortcuts={key ? describeKey(key, false) : undefined}
              title={key ? `${name} (${describeKey(key, mac)})` : name}
              disabled={!runs(found)}
              onClick={() => (onToggle ? onToggle() : run(command))}
            >
              <Icon name={icon} />
            </button>
          );
        })}
        <span className="tool-sep" aria-hidden="true" hidden={!onAdd} />
        <button type="button" className="tool-button add-activity" hidden={!onAdd} title="Add activity" onClick={onAdd}>
          <Icon name="plus" size={14} />
          <span className="tool-words">Add activity</span>
        </button>
      </div>
    </div>
  );
}
