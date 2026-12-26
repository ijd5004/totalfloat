// The inspector's Resources, Codes and fields, and Notes sections where the
// schedule can be edited: each change joins the pending edits as one command
// (detailEdits.ts), so it previews, waits, records and undoes like any other.

import { type FormEvent, useId, useRef, useState } from "react";

import type { Fields } from "../api";
import { dateText } from "../dates";
import type { CellProblem } from "../edit/cells";
import type { Change } from "../edit/editing";
import { Icon } from "../shell/icons";
import { type Details, type Held, askable, unitsLeft, unitsText } from "./details";
import {
  type DetailKind,
  type Edited,
  addNote,
  assignResource,
  assignRole,
  clearCode,
  clearUdf,
  deleteNote,
  detailKey,
  setCode,
  setNote,
  setUdf,
  setUnits,
  unassignResource,
  unassignRole,
  unitsOf,
} from "./detailEdits";

/** What the detail sections need of editing: the pending-edits flow. */
export interface DetailEditing {
  /** Whether what's shown can be edited. */
  enabled: boolean;
  /** Detail edits waiting to be applied. */
  waiting: readonly Change[];
  /** Refused edits, by key, and why. */
  marks: ReadonlyMap<string, CellProblem>;
  /** Adds an edit to what's waiting, in place of one under the same key. */
  change: (change: Change) => void;
  /** Takes a waiting edit back. */
  drop: (key: string) => void;
}

/** A refusal under the thing it's about. */
function Problem({ problem }: { problem: CellProblem | string | null | undefined }) {
  if (!problem) return null;
  const { message, hint } = typeof problem === "string" ? { message: problem, hint: undefined } : problem;
  return (
    <span className="inspector-problem" role="alert">
      {message}
      {hint && <span className="muted"> ({hint})</span>}
    </span>
  );
}

/**
 * A value typed in place: committed on Enter or on leaving if it changed, put
 * back on Escape. `onCommit` gives a problem to show, or null. `display`, if
 * given, is shown in place of `shown` while it isn't being typed in.
 */
function CommitInput({
  label,
  shown,
  display,
  placeholder,
  list,
  size,
  onCommit,
}: {
  label: string;
  shown: string;
  display?: string | undefined;
  placeholder?: string;
  list?: string;
  size?: number;
  onCommit: (text: string) => string | null;
}) {
  const [text, setText] = useState<string | null>(null);
  // While it has the focus it shows the value as typed, `display` or not.
  const [focused, setFocused] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  // Escape blurs the field, and that blur mustn't commit what it put back.
  const cancelling = useRef(false);
  const commit = () => {
    if (cancelling.current || text === null) return;
    const now = text;
    setText(null);
    if (now.trim() === shown.trim()) return;
    setProblem(onCommit(now));
  };
  return (
    <>
      <input
        className={`inspector-detail-input${problem ? " refused" : ""}`}
        aria-label={label}
        aria-invalid={problem ? true : undefined}
        value={text ?? (focused ? shown : (display ?? shown))}
        placeholder={placeholder}
        list={list}
        size={size}
        onFocus={() => {
          setFocused(true);
          setText(shown);
        }}
        onChange={(event) => setText(event.target.value)}
        onBlur={() => {
          setFocused(false);
          commit();
        }}
        onKeyDown={(event) => {
          if (event.nativeEvent.isComposing) return;
          if (event.key === "Enter") {
            event.preventDefault();
            commit();
          } else if (event.key === "Escape") {
            event.preventDefault();
            event.stopPropagation();
            setText(null);
            setProblem(null);
            cancelling.current = true;
            event.currentTarget.blur();
            cancelling.current = false;
          }
        }}
      />
      <Problem problem={problem} />
    </>
  );
}

/** The waiting edits of one activity, by key. */
function waitingFor(edit: DetailEditing, of: Edited): Map<string, Change> {
  const prefix = `detail:${of.id}:`;
  return new Map(edit.waiting.filter((change) => change.key.startsWith(prefix)).map((change) => [change.key, change]));
}

/** The name in a waiting edit's key, for those of one kind. */
function waitingNames(waiting: Map<string, Change>, of: Edited, kind: DetailKind): string[] {
  const prefix = detailKey(of.id, kind, "");
  return [...waiting.keys()].filter((key) => key.startsWith(prefix)).map((key) => key.slice(prefix.length));
}

/** Whether `names` holds `name`, as the server matches names: ignoring case. */
function holds(names: Iterable<string>, name: string): boolean {
  const wanted = name.toLowerCase();
  for (const n of names) if (n.toLowerCase() === wanted) return true;
  return false;
}

/** "Removing" and a button that keeps it. */
function Removing({ what, onKeep }: { what: string; onKeep: () => void }) {
  return (
    <span className="inspector-link-edit">
      <span className="inspector-pending-tag">Removing</span>
      <button type="button" className="inspector-undo" aria-label={`Keep ${what}`} onClick={onKeep}>
        Keep
      </button>
    </span>
  );
}

/** "Adding" and a button that takes it back. */
function Adding({ what, onDrop }: { what: string; onDrop: () => void }) {
  return (
    <span className="inspector-link-edit">
      <span className="inspector-pending-tag">Adding</span>
      <button type="button" className="inspector-remove" aria-label={`Don't add ${what}`} title="Don't add it" onClick={onDrop}>
        <Icon name="x" size={14} />
      </button>
    </span>
  );
}

/** The units a waiting assignment gives, or null. */
function unitsGiven(change: Change | undefined): number | null {
  const edit = change?.edit;
  return (edit?.op === "assign_resource" || edit?.op === "assign_role") && typeof edit.units === "number" ? edit.units : null;
}

/** The Resources section's list and its Assign form. */
export function ResourcesEdit({
  details,
  of,
  edit,
  known,
}: {
  details: Details;
  of: Edited;
  edit: DetailEditing;
  /** Resources and roles in the file, by short name, to suggest. */
  known: { resources: string[]; roles: string[] };
}) {
  const waiting = waitingFor(edit, of);
  const listId = useId();
  const [kind, setKind] = useState<"resource" | "role">("resource");
  const [name, setName] = useState("");
  const [units, setUnitsText] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  // Assignments waiting to be made. A role can wait to be added with no
  // resource where a resource fills it.
  const adding = (["resource", "role"] as const).flatMap((k) =>
    waitingNames(waiting, of, k)
      .map((n) => ({ kind: k, name: n, key: detailKey(of.id, k, n) }))
      .filter((a) => waiting.get(a.key)?.edit.op === (k === "resource" ? "assign_resource" : "assign_role")),
  );
  const assign = (event: FormEvent) => {
    event.preventDefault();
    const wanted = name.trim();
    if (!wanted) return;
    const given = unitsOf(units);
    if (given !== null && typeof given !== "number") {
      setProblem(`${given.message}: ${given.hint}`);
      return;
    }
    const on = details.assigned.filter((h) => h.kind === kind).map((h) => h.name);
    if (holds([...on, ...adding.filter((a) => a.kind === kind).map((a) => a.name)], wanted)) {
      setProblem(`${wanted} is on ${of.code} already`);
      return;
    }
    edit.change(kind === "resource" ? assignResource(of, wanted, given) : assignRole(of, wanted, given));
    setName("");
    setUnitsText("");
    setProblem(null);
  };
  const row = ({ kind: k, name: n, fills, count, budgeted, remaining }: Held) => {
    const key = detailKey(of.id, k, n);
    const removing = waiting.get(key)?.edit.op === (k === "resource" ? "unassign_resource" : "unassign_role");
    const unitsKey = detailKey(of.id, "units", n);
    const unitsWaiting = waiting.get(unitsKey);
    const typed = unitsWaiting?.edit.op === "set_assignment_units" ? unitsWaiting.edit.remaining_units : undefined;
    // Typed as held; shown rounded while it isn't being typed in.
    const unitsShown = String(typed ?? remaining ?? "");
    // Units are set on a resource on the activity once; the server refuses one on it twice.
    const settable = k === "resource" && count === 1;
    return (
      <li key={key} className={`inspector-detail-row${removing ? " removed" : unitsWaiting ? " typed" : ""}`}>
        <span className="inspector-detail-name">
          {n}
          {k === "role" && <span className="muted"> (role)</span>}
          {fills.length > 0 && <span className="muted"> as {fills.join(", ")}</span>}
          {!settable && <span className="muted">, {unitsLeft(remaining, budgeted)}</span>}
        </span>
        {removing ? (
          <Removing what={n} onKeep={() => edit.drop(key)} />
        ) : (
          <span className="inspector-link-edit">
            {settable && (
              <>
                <CommitInput
                  label={`Remaining units of ${n}`}
                  shown={unitsShown}
                  display={typed === undefined ? unitsText(remaining) : undefined}
                  placeholder="units"
                  size={6}
                  onCommit={(text) => {
                    const value = unitsOf(text);
                    // Empty, or back to what's held: nothing to change.
                    if (value === null || value === remaining) {
                      edit.drop(unitsKey);
                      return null;
                    }
                    if (typeof value !== "number") return `${value.message}: ${value.hint}`;
                    edit.change(setUnits(of, n, value));
                    return null;
                  }}
                />
                <span className="muted">{budgeted === null ? "left" : `left of ${unitsText(budgeted)}`}</span>
              </>
            )}
            <button
              type="button"
              className="inspector-remove"
              aria-label={`Unassign ${n}`}
              title="Unassign it"
              onClick={() => edit.change(k === "resource" ? unassignResource(of, n) : unassignRole(of, n))}
            >
              <Icon name="x" size={14} />
            </button>
          </span>
        )}
        {/* A refusal under its own row: an unassign's while it's removing, and
            a resource's units; an assignment waiting has its own row. */}
        {removing && <Problem problem={edit.marks.get(key)} />}
        {k === "resource" && <Problem problem={edit.marks.get(unitsKey)} />}
      </li>
    );
  };
  return (
    <>
      {details.assigned.length + adding.length === 0 ? (
        <p className="inspector-empty">No resources or roles assigned.</p>
      ) : (
        <ul className="inspector-list inspector-detail-list">
          {details.assigned.map(row)}
          {adding.map((a) => (
            <li key={`add:${a.key}`} className="inspector-detail-row typed adding">
              <span className="inspector-detail-name">
                {a.name}
                {a.kind === "role" && <span className="muted"> (role)</span>}
                {unitsGiven(waiting.get(a.key)) !== null && <span className="muted">, {unitsGiven(waiting.get(a.key))} units</span>}
              </span>
              <Adding what={a.name} onDrop={() => edit.drop(a.key)} />
              <Problem problem={edit.marks.get(a.key)} />
            </li>
          ))}
        </ul>
      )}
      <form className="inspector-detail-form" aria-label={`Assign a resource or role to ${of.code}`} onSubmit={assign}>
        <select aria-label="Assign a" value={kind} onChange={(event) => setKind(event.target.value as "resource" | "role")}>
          <option value="resource">Resource</option>
          <option value="role">Role</option>
        </select>
        <input
          className="inspector-detail-input"
          aria-label={kind === "resource" ? "Resource ID or name" : "Role ID or name"}
          placeholder={kind === "resource" ? "Resource ID or name" : "Role ID or name"}
          list={listId}
          value={name}
          onChange={(event) => setName(event.target.value)}
        />
        <datalist id={listId}>
          {(kind === "resource" ? known.resources : known.roles).map((n) => (
            <option key={n} value={n} />
          ))}
        </datalist>
        <input className="inspector-detail-input" aria-label="Units" placeholder="units" size={6} value={units} onChange={(event) => setUnitsText(event.target.value)} />
        <button type="submit" className="inspector-detail-button">
          Assign
        </button>
        <Problem problem={problem} />
      </form>
    </>
  );
}

/** The value a waiting code or field edit gives, or what's held. */
function shownValue(waiting: Change | undefined, held: string): string {
  const edit = waiting?.edit;
  if (edit?.op === "set_code") return edit.value;
  if (edit?.op === "set_udf") return edit.value;
  if (edit?.op === "clear_code" || edit?.op === "clear_udf") return "";
  return held;
}

/** The hint a user-defined field's input gives for its data type. */
function udfPlaceholder(dataType: string): string {
  if (dataType.endsWith("date")) return "YYYY-MM-DD HH:MM";
  if (dataType.includes("int")) return "a whole number";
  if (dataType.includes("number") || dataType.includes("cost") || dataType.includes("float")) return "a number";
  if (dataType.includes("indicator")) return "0 to 4, or UDF_G0 to UDF_G4";
  return "text";
}

/** The Codes and fields section: a value for each code type and user field. */
export function CodesEdit({ details, of, edit, fields }: { details: Details; of: Edited; edit: DetailEditing; fields: Fields }) {
  const waiting = waitingFor(edit, of);
  const listBase = useId();
  // Projects' code types that share a name are one box, with all their values.
  const byName = new Map<string, Map<string, string>>();
  for (const type of fields.activity_codes) {
    if (!askable(type.name)) continue;
    const values = byName.get(type.name) ?? new Map<string, string>();
    for (const v of type.values) if (!values.has(v.value)) values.set(v.value, v.description);
    byName.set(type.name, values);
  }
  const types = [...byName].map(([name, values]) => ({ name, values: [...values].map(([value, description]) => ({ value, description })) }));
  const udfs = [...new Map(fields.activity_udfs.map((udf) => [udf.label, udf])).values()].filter((udf) => askable(udf.label));
  const heldCode = new Map(details.codes.map((code) => [code.type, code.value]));
  const heldUdf = new Map(details.udfs.map((udf) => [udf.label, udf.value]));
  if (types.length + udfs.length === 0) return <p className="inspector-empty">The file has no activity code types or user fields.</p>;
  return (
    <dl className="inspector-pairs inspector-detail-pairs">
      {types.map((type, k) => {
        const key = detailKey(of.id, "code", type.name);
        const held = heldCode.get(type.name) ?? "";
        const shown = shownValue(waiting.get(key), held);
        const list = `${listBase}-code-${k}`;
        return (
          <div key={`c:${type.name}`} className={waiting.has(key) ? "typed" : undefined}>
            <dt>{type.name}</dt>
            <dd>
              <CommitInput
                label={`${type.name} of ${of.code}`}
                shown={shown}
                placeholder="None"
                list={list}
                onCommit={(text) => {
                  const value = text.trim();
                  // Back to what's held: nothing to change.
                  if (value === held) edit.drop(key);
                  else edit.change(value === "" ? clearCode(of, type.name) : setCode(of, type.name, value));
                  return null;
                }}
              />
              <datalist id={list}>
                {type.values.map((v) => (
                  <option key={v.value} value={v.value}>
                    {v.description}
                  </option>
                ))}
              </datalist>
              <Problem problem={edit.marks.get(key)} />
            </dd>
          </div>
        );
      })}
      {udfs.map((udf) => {
        const key = detailKey(of.id, "udf", udf.label);
        const held = heldUdf.get(udf.label) ?? "";
        const shown = shownValue(waiting.get(key), held);
        // A date shows in the date format chosen, and is typed as the server takes it.
        const date = udf.data_type.endsWith("date");
        return (
          <div key={`u:${udf.label}`} className={waiting.has(key) ? "typed" : undefined}>
            <dt>{udf.label}</dt>
            <dd>
              <CommitInput
                label={`${udf.label} of ${of.code}`}
                shown={shown}
                display={date ? dateText(shown) : undefined}
                placeholder={udfPlaceholder(udf.data_type)}
                onCommit={(text) => {
                  const value = text.trim();
                  if (value === held) edit.drop(key);
                  else edit.change(value === "" ? clearUdf(of, udf.label) : setUdf(of, udf.label, value));
                  return null;
                }}
              />
              <Problem problem={edit.marks.get(key)} />
            </dd>
          </div>
        );
      })}
    </dl>
  );
}

/** The Notes section: each note by topic, editable as plain text, and a form to add one. */
export function NotesEdit({ details, of, edit, topics }: { details: Details; of: Edited; edit: DetailEditing; topics: readonly string[] }) {
  const waiting = waitingFor(edit, of);
  const listId = useId();
  const [editing, setEditing] = useState<{ topic: string; text: string } | null>(null);
  const [topic, setTopic] = useState("");
  const [text, setText] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const held = new Map(details.notes.map((note) => [note.topic, note.text]));
  const adding = waitingNames(waiting, of, "note").filter((t) => !held.has(t));
  // The file's topics for activities, less those this one has a note under.
  const offered = topics.filter((t) => !holds([...held.keys(), ...adding], t));
  const add = (event: FormEvent) => {
    event.preventDefault();
    const name = topic.trim();
    if (!name || text.trim() === "") return;
    if (holds([...held.keys(), ...adding], name)) {
      setProblem(`${of.code} has a note under ${name} already; edit that one`);
      return;
    }
    edit.change(addNote(of, name, text));
    setTopic("");
    setText("");
    setProblem(null);
  };
  return (
    <>
      {details.notes.length + adding.length === 0 ? (
        <p className="inspector-empty">No notes.</p>
      ) : (
        <dl className="inspector-notes">
          {details.notes.map((note) => {
            const key = detailKey(of.id, "note", note.topic);
            const change = waiting.get(key)?.edit;
            const deleting = change?.op === "delete_note";
            const shown = change?.op === "set_note" ? change.text : note.text;
            const open = editing?.topic === note.topic;
            return (
              <div key={key} className={deleting ? "removed" : change ? "typed" : undefined}>
                <dt>{note.topic || "Note"}</dt>
                <dd>
                  {open ? (
                    <form
                      className="inspector-note-form"
                      aria-label={`Edit the note under ${note.topic}`}
                      onSubmit={(event) => {
                        event.preventDefault();
                        // Unchanged, the note is left as stored.
                        if (editing.text === note.text) edit.drop(key);
                        else edit.change(setNote(of, note.topic, editing.text));
                        setEditing(null);
                      }}
                    >
                      <textarea
                        aria-label={`Note under ${note.topic}`}
                        rows={4}
                        value={editing.text}
                        onChange={(event) => setEditing({ topic: note.topic, text: event.target.value })}
                        onKeyDown={(event) => {
                          if (event.key === "Escape") {
                            event.preventDefault();
                            event.stopPropagation();
                            setEditing(null);
                          }
                        }}
                      />
                      <span className="inspector-note-hint muted">Saved as plain text, a paragraph a line: lists, links and other formatting in the note are lost.</span>
                      <span className="inspector-note-actions">
                        <button type="submit" className="inspector-detail-button">
                          Save
                        </button>
                        <button type="button" className="inspector-undo" onClick={() => setEditing(null)}>
                          Cancel
                        </button>
                      </span>
                    </form>
                  ) : (
                    <>
                      <span className="inspector-note-text">{shown}</span>
                      {/* A note with no topic can't be named to the server. */}
                      {note.topic !== "" &&
                        (deleting ? (
                          <Removing what={`the note under ${note.topic}`} onKeep={() => edit.drop(key)} />
                        ) : (
                          <span className="inspector-note-actions">
                            <button
                              type="button"
                              className="inspector-undo"
                              aria-label={`Edit the note under ${note.topic}`}
                              // One note is edited at a time, so its text isn't lost.
                              disabled={editing !== null}
                              onClick={() => setEditing({ topic: note.topic, text: shown })}
                            >
                              Edit
                            </button>
                            <button type="button" className="inspector-undo" aria-label={`Delete the note under ${note.topic}`} onClick={() => edit.change(deleteNote(of, note.topic))}>
                              Delete
                            </button>
                          </span>
                        ))}
                    </>
                  )}
                  <Problem problem={edit.marks.get(key)} />
                </dd>
              </div>
            );
          })}
          {adding.map((t) => {
            const key = detailKey(of.id, "note", t);
            const change = waiting.get(key)?.edit;
            return (
              <div key={key} className="typed adding">
                <dt>{t}</dt>
                <dd>
                  <span className="inspector-note-text">{change?.op === "add_note" ? change.text : ""}</span>
                  <Adding what={`the note under ${t}`} onDrop={() => edit.drop(key)} />
                  <Problem problem={edit.marks.get(key)} />
                </dd>
              </div>
            );
          })}
        </dl>
      )}
      <form className="inspector-note-form" aria-label={`Add a note to ${of.code}`} onSubmit={add}>
        <input className="inspector-detail-input" aria-label="Notebook topic" placeholder="Notebook topic" list={listId} value={topic} onChange={(event) => setTopic(event.target.value)} />
        <datalist id={listId}>
          {offered.map((t) => (
            <option key={t} value={t} />
          ))}
        </datalist>
        <textarea aria-label="New note" placeholder="The note, as plain text" rows={3} value={text} onChange={(event) => setText(event.target.value)} />
        <span className="inspector-note-actions">
          <button type="submit" className="inspector-detail-button">
            Add note
          </button>
        </span>
        <Problem problem={problem} />
      </form>
    </>
  );
}
