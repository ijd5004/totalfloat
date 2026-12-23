// An activity's resources, codes, user fields and notes, edited from the
// inspector, as the pending-edits flow takes them: one edit command each, with
// a key it waits under, so a second change to the same thing replaces the
// first, and words for the Changes panel.

import type { Change } from "../edit/editing";
import type { CellProblem } from "../edit/cells";

/** The activity edited: its `task_id`, Activity ID and project (`proj_id`). */
export interface Edited {
  id: number;
  code: string;
  project?: number;
}

/** What a detail edit is about, as its key names it. */
export type DetailKind = "resource" | "units" | "role" | "code" | "udf" | "note";

/** The key a detail edit of activity `id` waits under: `detail:<id>:<kind>:<name>`. */
export function detailKey(id: number, kind: DetailKind, name: string): string {
  return `detail:${id}:${kind}:${name}`;
}

/** Whether a waiting change is a detail edit. */
export function isDetailKey(key: string): boolean {
  return key.startsWith("detail:");
}

function change(of: Edited, kind: DetailKind, name: string, edit: Change["edit"], words: string): Change {
  return { key: detailKey(of.id, kind, name), edit, words: `${of.code}: ${words}`, ...(of.project === undefined ? {} : { project: of.project }) };
}

/**
 * Units as typed: a number, at least zero, or empty for none given. A
 * resource's units are hours for labor and nonlabor, and its own unit for
 * material.
 */
export function unitsOf(text: string): number | null | CellProblem {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  const value = Number(trimmed);
  if (!Number.isFinite(value) || value < 0) return { message: `"${trimmed}" isn't a number of units`, hint: "type a number such as 40, or leave it empty" };
  return value;
}

/** Puts a resource on the activity, with units if given. */
export function assignResource(of: Edited, resource: string, units: number | null): Change {
  const name = resource.trim();
  return change(
    of,
    "resource",
    name,
    { op: "assign_resource", activity: of.code, resource: name, ...(units === null ? {} : { units }) },
    `${name} assigned${units === null ? "" : `, ${units} units`}`,
  );
}

/** Sets an assigned resource's remaining units. */
export function setUnits(of: Edited, resource: string, units: number): Change {
  return change(of, "units", resource, { op: "set_assignment_units", activity: of.code, resource, remaining_units: units }, `${resource} remaining units set to ${units}`);
}

/** Takes a resource off the activity. */
export function unassignResource(of: Edited, resource: string): Change {
  return change(of, "resource", resource, { op: "unassign_resource", activity: of.code, resource }, `${resource} unassigned`);
}

/** Puts a role on the activity, with units if given. */
export function assignRole(of: Edited, role: string, units: number | null): Change {
  const name = role.trim();
  return change(
    of,
    "role",
    name,
    { op: "assign_role", activity: of.code, role: name, ...(units === null ? {} : { units }) },
    `role ${name} assigned${units === null ? "" : `, ${units} units`}`,
  );
}

/** Takes a role with no resource off the activity. */
export function unassignRole(of: Edited, role: string): Change {
  return change(of, "role", role, { op: "unassign_role", activity: of.code, role }, `role ${role} unassigned`);
}

/** Gives the activity a value of a code type, in place of any it holds. */
export function setCode(of: Edited, type: string, value: string): Change {
  return change(of, "code", type, { op: "set_code", activity: of.code, code_type: type, value }, `${type} set to ${value}`);
}

/** Takes the activity's value of a code type off. */
export function clearCode(of: Edited, type: string): Change {
  return change(of, "code", type, { op: "clear_code", activity: of.code, code_type: type }, `${type} cleared`);
}

/** Sets a user-defined field; the server checks the value against the field's type. */
export function setUdf(of: Edited, label: string, value: string): Change {
  return change(of, "udf", label, { op: "set_udf", activity: of.code, field: label, value }, `${label} set to ${value}`);
}

/** Takes a user-defined field's value off. */
export function clearUdf(of: Edited, label: string): Change {
  return change(of, "udf", label, { op: "clear_udf", activity: of.code, field: label }, `${label} cleared`);
}

/** Adds a note under a notebook topic. The server stores the text as a paragraph a line. */
export function addNote(of: Edited, topic: string, text: string): Change {
  const name = topic.trim();
  return change(of, "note", name, { op: "add_note", activity: of.code, topic: name, text }, `note added under ${name}`);
}

/** Replaces the note under a topic. */
export function setNote(of: Edited, topic: string, text: string): Change {
  return change(of, "note", topic, { op: "set_note", activity: of.code, topic, text }, `note under ${topic} changed`);
}

/** Deletes the note under a topic. */
export function deleteNote(of: Edited, topic: string): Change {
  return change(of, "note", topic, { op: "delete_note", activity: of.code, topic }, `note under ${topic} deleted`);
}
