// @vitest-environment jsdom
import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { Api, type StartState } from "../api";
import { inspectOf } from "../api/testing";
import { Registry } from "../commands";
import { Shell } from "./Shell";

afterEach(() => {
  cleanup();
  sessionStorage.clear();
});

interface Asked {
  url: string;
  method: string;
  body: unknown;
}

const NO_WBS = { schema: "totalfloat.wbs/1", projects: [] };
const NO_FIELDS = { schema: "totalfloat.fields/1", activity_codes: [], activity_udfs: [] };

/**
 * A server started with no file when `opensFiles`, recording requests. A
 * file picked in the page joins the list of schedules opened lately; one
 * named `refused.xer` is refused as not a schedule. With `crews`, each file
 * opened has its own one resource: `R1` for the first, `R2` for the next.
 */
function serving(opensFiles: boolean, recent: StartState["recent"] = [], crews = false) {
  const asked: Asked[] = [];
  const state: StartState = { schema: "totalfloat.start/1", showing: opensFiles, opens_files: opensFiles, recent };
  let location = opensFiles ? "No schedule open" : "plant.xer";
  let opens = 0;
  let resources: { short_name: string; name: string }[] = [];
  const json = (body: unknown, status = 200) => new Response(JSON.stringify(body), { status });
  const summary = () =>
    json({ location, branch: null, head: null, writable: false, calculated: true, inspect: { ...inspectOf(location, []), resources } });
  const opened = (name: string) => {
    location = name;
    opens += 1;
    if (crews) resources = [{ short_name: `R${opens}`, name: `Crew ${opens}` }];
    state.showing = false;
    return summary();
  };
  const fetcher: typeof fetch = (input, init) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    asked.push({ url, method, body: init?.body });
    if (url === "/api/1/start") return Promise.resolve(json(state));
    if (url.startsWith("/api/1/start/open")) {
      const name = new URL(url, "http://x").searchParams.get("name") ?? "";
      if (name === "refused.xer") {
        const error = {
          code: "not-a-schedule",
          message: "refused.xer can't be opened: it isn't an XER file or an MS Project XML file",
          hint: "pick a Primavera P6 .xer export, or a file saved from MS Project as XML",
        };
        return Promise.resolve(json({ schema: "totalfloat.error/1", error }, 422));
      }
      state.recent = [{ location: `/data/opened/1/${name}`, name, kind: "file", found: true }, ...state.recent];
      return Promise.resolve(opened(name));
    }
    if (url === "/api/1/start/sample") return Promise.resolve(opened("Sample: Plant & Yard Upgrade"));
    if (url === "/api/1/start/recent") {
      const { location: wanted } = JSON.parse(String(init?.body)) as { location: string };
      return Promise.resolve(opened(state.recent.find((entry) => entry.location === wanted)?.name ?? wanted));
    }
    if (url.startsWith("/api/1/summary")) return Promise.resolve(summary());
    if (url.startsWith("/api/1/usage")) {
      const error = { code: "no-usage", message: "No usage in this test.", hint: "" };
      return Promise.resolve(json({ schema: "totalfloat.error/1", error }, 422));
    }
    if (url.startsWith("/api/1/rows")) return Promise.resolve(json({ count: 0 }));
    if (url.startsWith("/api/1/wbs")) return Promise.resolve(json(NO_WBS));
    if (url.startsWith("/api/1/fields")) return Promise.resolve(json(NO_FIELDS));
    return Promise.resolve(json({ count: 0, id: [], predecessor: [], successor: [], type: [], lag_hours: [], driving: [] }));
  };
  return { api: new Api(null, fetcher), asked, state, fetcher };
}

async function settle() {
  await act(async () => {
    for (let i = 0; i < 20; i++) await Promise.resolve();
  });
}

function openMenu(): HTMLElement {
  fireEvent.click(screen.getByRole("button", { name: "Menu" }));
  return screen.getByRole("menu", { name: "Menu" });
}

/** The items of one of the open Menu's sections, as their text. */
function itemsOf(section: string): HTMLElement[] {
  return within(screen.getByRole("group", { name: section })).getAllByRole("menuitem");
}

async function shown(opensFiles: boolean, recent: StartState["recent"] = [], crews = false) {
  const server = serving(opensFiles, recent, crews);
  const registry = new Registry();
  render(<Shell api={server.api} registry={registry} follow={false} />);
  await settle();
  return { ...server, registry };
}

describe("opening a schedule from the page", () => {
  it("shows the whole app, empty, with what needs a schedule disabled", async () => {
    const { registry } = await shown(true);
    // The app's own parts, with nothing in them.
    expect(screen.getByRole("region", { name: "Activity grid" })).toBeTruthy();
    expect(document.querySelector(".toolbar")).toBeTruthy();
    expect(screen.getByRole("button", { name: /No schedule open/ })).toHaveProperty("disabled", true);
    // The views but the schedule's, the zoom and the toggles wait for a schedule.
    const tabs = within(screen.getByRole("tablist", { name: "Views" })).getAllByRole("tab");
    expect(tabs.filter((tab) => !(tab as HTMLButtonElement).disabled).map((tab) => tab.textContent)).toEqual(["Schedule"]);
    for (const zoom of within(screen.getByRole("radiogroup", { name: "Zoom" })).getAllByRole("radio")) {
      expect(zoom).toHaveProperty("disabled", true);
    }
    expect(screen.getByRole("button", { name: /Driving path/ })).toHaveProperty("disabled", true);
    expect(screen.getByRole("button", { name: "Right column" })).toHaveProperty("disabled", false);
    expect(document.querySelector(".toolbar-grid")?.hasAttribute("inert")).toBe(true);
    // The details pane shows, empty, and nothing says a file is open.
    expect(screen.getByRole("complementary", { name: "Inspector" })).toBeTruthy();
    expect(screen.queryByText("Plain file, read-only")).toBeNull();
    // The Menu opens files first; the rest is there, marked as unable to run.
    openMenu();
    const file = itemsOf("File");
    expect(file.slice(0, 2).map((item) => item.textContent)).toEqual(["Open a schedule…", "Open the sample"]);
    expect(file.slice(0, 2).every((item) => item.getAttribute("aria-disabled") === null)).toBe(true);
    const exportItem = file.find((item) => item.textContent?.startsWith("Export"));
    expect(exportItem?.getAttribute("aria-disabled")).toBe("true");
    expect(within(screen.getByRole("group", { name: "Schedule" })).getAllByRole("menuitem").every((item) => item.getAttribute("aria-disabled") === "true")).toBe(true);
    expect(screen.queryByRole("group", { name: "Opened lately" })).toBeNull();
    // Their keys do nothing, and the palette doesn't offer them.
    const reload = { key: "r", code: "KeyR", altKey: true, shiftKey: false, ctrlKey: false, metaKey: false };
    expect(registry.press(reload)).toBe(false);
    expect(registry.search("").map((action) => action.id)).not.toContain("data.reload");
    expect(registry.search("open").map((action) => action.id)).toEqual(expect.arrayContaining(["file.open", "file.sample"]));
  });

  it("opens a file picked in the page, enables the commands, and lists the file as opened lately", async () => {
    const { asked } = await shown(true);
    openMenu();
    const field = screen.getByLabelText<HTMLInputElement>("Schedule file");
    let clicked = false;
    field.addEventListener("click", (event) => {
      clicked = true;
      event.preventDefault();
    });
    fireEvent.click(screen.getByRole("menuitem", { name: "Open a schedule…" }));
    expect(clicked).toBe(true);
    const file = new File(["ERMHDR\t23.12"], "plan.xer");
    fireEvent.change(field, { target: { files: [file] } });
    await settle();
    const sent = asked.find((a) => a.url.startsWith("/api/1/start/open"));
    expect(sent?.url).toBe("/api/1/start/open?name=plan.xer");
    expect(sent?.method).toBe("POST");
    expect(sent?.body).toBe(file);
    expect(screen.getByText("Opened plan.xer.")).toBeTruthy();
    // A schedule is open: the views and zoom can be used.
    const tabs = within(screen.getByRole("tablist", { name: "Views" })).getAllByRole("tab");
    expect(tabs.every((tab) => !(tab as HTMLButtonElement).disabled)).toBe(true);
    expect(screen.getByRole("radio", { name: "Fit" })).toHaveProperty("disabled", false);
    expect(document.querySelector(".toolbar-grid")?.hasAttribute("inert")).toBe(false);
    openMenu();
    expect(itemsOf("Opened lately").map((item) => item.textContent)).toEqual(["plan.xer (read-only)"]);
    expect(itemsOf("Schedule").some((item) => item.getAttribute("aria-disabled") === null)).toBe(true);
  });

  it("shows a second file opened under the same name as a new schedule", async () => {
    const { asked } = await shown(true, [], true);
    const field = screen.getByLabelText<HTMLInputElement>("Schedule file");
    const pick = async () => {
      fireEvent.change(field, { target: { files: [new File(["ERMHDR\t23.12"], "plan.xer")] } });
      await settle();
    };
    const usageOf = () =>
      asked.filter((a) => a.url.startsWith("/api/1/usage")).map((a) => new URL(a.url, "http://x").searchParams.get("resource"));
    await pick();
    fireEvent.click(screen.getByRole("tab", { name: "Resources" }));
    await settle();
    expect(usageOf()).toEqual(["R1"]);
    // The second plan.xer has R2 and no R1: the usage panel starts over on R2.
    await pick();
    expect(usageOf().at(-1)).toBe("R2");
  });

  it("keeps the commands that need a schedule waiting until the server says whether one is open", async () => {
    const json = (body: unknown) => new Response(JSON.stringify(body), { status: 200 });
    const fetcher: typeof fetch = (input) => {
      const url = String(input);
      // The server never answers what it opens.
      if (url === "/api/1/start") return new Promise<Response>(() => {});
      if (url.startsWith("/api/1/summary")) {
        return Promise.resolve(json({ location: "plant.xer", branch: null, head: null, writable: false, calculated: true, inspect: inspectOf("plant.xer", []) }));
      }
      if (url.startsWith("/api/1/fields")) return Promise.resolve(json(NO_FIELDS));
      if (url.startsWith("/api/1/wbs")) return Promise.resolve(json(NO_WBS));
      return Promise.resolve(json({ count: 0, id: [], predecessor: [], successor: [], type: [], lag_hours: [], driving: [] }));
    };
    const registry = new Registry();
    render(<Shell api={new Api(null, fetcher)} registry={registry} follow={false} />);
    await settle();
    expect(screen.getByRole("radio", { name: "Fit" })).toHaveProperty("disabled", true);
    expect(document.querySelector(".project-picker .project")).toHaveProperty("disabled", true);
    expect(registry.search("reload").map((action) => action.id)).not.toContain("data.reload");
    // Nothing yet says nothing is open: the schedule's name shows, and no details pane opens.
    expect(screen.queryByRole("button", { name: /No schedule open/ })).toBeNull();
    expect(screen.queryByRole("complementary", { name: "Inspector" })).toBeNull();
    // And no box offers to open a file.
    expect(screen.queryByRole("dialog", { name: "Open a schedule" })).toBeNull();
  });

  it("opens the sample from the Menu", async () => {
    const { asked } = await shown(true);
    openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Open the sample" }));
    await settle();
    expect(asked.some((a) => a.url === "/api/1/start/sample" && a.method === "POST")).toBe(true);
    expect(screen.getByText("Opened the sample.")).toBeTruthy();
  });

  it("lists the schedules opened lately, marks one that's gone, and opens one", async () => {
    const { asked } = await shown(true, [
      { location: "/work/plant.tfdb", name: "plant.tfdb", kind: "store", found: true },
      { location: "/work/old/gone.xer", name: "gone.xer", kind: "file", found: false },
      { location: "/work/plan.xer", name: "plan.xer", kind: "file", found: true },
    ]);
    openMenu();
    const items = itemsOf("Opened lately");
    expect(items.map((item) => item.textContent)).toEqual(["plant.tfdb (history)", "gone.xer (not found)", "plan.xer (read-only)"]);
    expect(items.map((item) => item.getAttribute("aria-disabled"))).toEqual([null, "true", null]);
    fireEvent.click(items[1] as HTMLElement);
    expect(asked.some((a) => a.url === "/api/1/start/recent")).toBe(false);
    fireEvent.click(items[0] as HTMLElement);
    await settle();
    const sent = asked.find((a) => a.url === "/api/1/start/recent");
    expect(sent?.method).toBe("POST");
    expect(JSON.parse(String(sent?.body))).toEqual({ location: "/work/plant.tfdb" });
  });

  it("says why a file wasn't opened, and stays empty", async () => {
    await shown(true);
    fireEvent.change(screen.getByLabelText("Schedule file"), { target: { files: [new File(["just text"], "refused.xer")] } });
    await settle();
    expect(screen.getByText(/it isn't an XER file or an MS Project XML file/)).toBeTruthy();
    expect(screen.getByRole("button", { name: /No schedule open/ })).toHaveProperty("disabled", true);
  });

  it("offers no opening when serve was given a schedule, and leaves every command as it was", async () => {
    const { registry } = await shown(false);
    expect(screen.queryByLabelText("Schedule file")).toBeNull();
    openMenu();
    expect(screen.queryByRole("menuitem", { name: "Open a schedule…" })).toBeNull();
    expect(screen.queryByRole("group", { name: "Opened lately" })).toBeNull();
    expect(screen.getByRole("radio", { name: "Fit" })).toHaveProperty("disabled", false);
    expect(registry.search("reload").map((action) => action.id)).toContain("data.reload");
  });
});

describe("the open box on an empty start", () => {
  const box = () => screen.queryByRole("dialog", { name: "Open a schedule" });
  const menuButton = () => screen.getByRole("button", { name: "Menu" });

  it("shows on an empty start, over the app, blocking nothing", async () => {
    await shown(true);
    const shownBox = box();
    expect(shownBox).toBeTruthy();
    expect(shownBox?.getAttribute("aria-modal")).toBe("false");
    expect(shownBox?.getAttribute("aria-describedby")).toBe("open-box-words");
    // Nothing else had focus, so its button has it: Enter opens a file.
    expect(document.activeElement).toBe(within(shownBox as HTMLElement).getByRole("button", { name: "Choose a file…" }));
    // No backdrop, and nothing behind it is made inert.
    expect(document.querySelector(".overlay")).toBeNull();
    expect(document.querySelector(".workspace")?.hasAttribute("inert")).toBe(false);
    expect(screen.getByRole("button", { name: /No schedule open/ })).toHaveProperty("disabled", true);
  });

  it("opens a file from the box, as the Menu's Open a schedule does", async () => {
    const { asked } = await shown(true);
    const field = screen.getByLabelText<HTMLInputElement>("Schedule file");
    let clicked = false;
    field.addEventListener("click", (event) => {
      clicked = true;
      event.preventDefault();
    });
    fireEvent.click(within(box() as HTMLElement).getByRole("button", { name: "Choose a file…" }));
    expect(clicked).toBe(true);
    fireEvent.change(field, { target: { files: [new File(["ERMHDR\t23.12"], "plan.xer")] } });
    await settle();
    expect(asked.find((a) => a.url.startsWith("/api/1/start/open"))?.url).toBe("/api/1/start/open?name=plan.xer");
    expect(screen.getByText("Opened plan.xer.")).toBeTruthy();
    // The box goes, and the grid has the focus the box's button had.
    expect(box()).toBeNull();
    expect(document.activeElement).toBe(document.querySelector(".grid-body"));
  });

  it("says why a file from the box wasn't opened, and stays", async () => {
    await shown(true);
    const field = screen.getByLabelText<HTMLInputElement>("Schedule file");
    field.addEventListener("click", (event) => event.preventDefault());
    fireEvent.click(within(box() as HTMLElement).getByRole("button", { name: "Choose a file…" }));
    expect(box()).toBeTruthy();
    fireEvent.change(field, { target: { files: [new File(["just text"], "refused.xer")] } });
    await settle();
    expect(screen.getByText(/it isn't an XER file or an MS Project XML file/)).toBeTruthy();
    expect(box()).toBeTruthy();
  });

  it("closes with its close button or Esc, leaving the empty app as it was", async () => {
    await shown(true);
    fireEvent.click(within(box() as HTMLElement).getByRole("button", { name: "Close" }));
    expect(box()).toBeNull();
    expect(document.activeElement).toBe(menuButton());
    expect(screen.getByRole("button", { name: /No schedule open/ })).toHaveProperty("disabled", true);
    expect(screen.getByRole("complementary", { name: "Inspector" })).toBeTruthy();
    cleanup();
    sessionStorage.clear();

    // Esc in the box closes it, and nothing behind the box hears it.
    await shown(true);
    const heard: string[] = [];
    const listen = (event: KeyboardEvent) => heard.push(event.key);
    window.addEventListener("keydown", listen);
    try {
      fireEvent.keyDown(within(box() as HTMLElement).getByRole("button", { name: "Choose a file…" }), { key: "Escape", code: "Escape" });
    } finally {
      window.removeEventListener("keydown", listen);
    }
    expect(box()).toBeNull();
    expect(heard).toEqual([]);
    expect(document.activeElement).toBe(menuButton());
    expect(screen.getByRole("complementary", { name: "Inspector" })).toBeTruthy();
  });

  it("stays closed after the page is loaded again", async () => {
    await shown(true);
    fireEvent.click(within(box() as HTMLElement).getByRole("button", { name: "Close" }));
    cleanup();
    // The same tab, loaded again: its session remembers the box was closed.
    await shown(true);
    expect(screen.getByRole("button", { name: /No schedule open/ })).toHaveProperty("disabled", true);
    expect(box()).toBeNull();
  });

  it("leaves the Menu, help and the right column working while it shows", async () => {
    await shown(true);
    openMenu();
    expect(itemsOf("File").slice(0, 2).map((item) => item.textContent)).toEqual(["Open a schedule…", "Open the sample"]);
    expect(box()).toBeTruthy();
    fireEvent.click(screen.getByRole("menuitem", { name: /Keyboard shortcuts/ }));
    expect(screen.getByRole("dialog", { name: /Keyboard shortcuts/ })).toBeTruthy();
    fireEvent.keyDown(screen.getByRole("dialog", { name: /Keyboard shortcuts/ }), { key: "Escape", code: "Escape" });
    expect(screen.getByRole("complementary", { name: "Inspector" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Right column" }));
    expect(screen.queryByRole("complementary", { name: "Inspector" })).toBeNull();
    expect(box()).toBeTruthy();
  });

  it("leaves the Menu's keys working while it shows", async () => {
    await shown(true);
    expect(box()).toBeTruthy();
    fireEvent.keyDown(window, { key: "M", code: "KeyM", altKey: true, shiftKey: true });
    expect(screen.getByRole("menu", { name: "Menu" })).toBeTruthy();
    fireEvent.keyDown(window, { key: "M", code: "KeyM", altKey: true, shiftKey: true });
    expect(screen.queryByRole("menu", { name: "Menu" })).toBeNull();
    // Alt pressed and let go on its own.
    fireEvent.keyDown(window, { key: "Alt", code: "AltLeft", altKey: true });
    fireEvent.keyUp(window, { key: "Alt", code: "AltLeft" });
    expect(screen.getByRole("menu", { name: "Menu" })).toBeTruthy();
    expect(box()).toBeTruthy();
  });

  it("picks no second file while one is opening", async () => {
    const server = serving(true);
    let finish = () => {};
    // The open waits until `finish` is called.
    const fetcher: typeof fetch = (input, init) => {
      if (String(input).startsWith("/api/1/start/open")) {
        return new Promise<void>((resolve) => {
          finish = resolve;
        }).then(() => server.fetcher(input, init));
      }
      return server.fetcher(input, init);
    };
    render(<Shell api={new Api(null, fetcher)} registry={new Registry()} follow={false} />);
    await settle();
    const field = screen.getByLabelText<HTMLInputElement>("Schedule file");
    let clicks = 0;
    field.addEventListener("click", (event) => {
      clicks += 1;
      event.preventDefault();
    });
    const choose = () => fireEvent.click(within(box() as HTMLElement).getByRole("button", { name: "Choose a file…" }));
    choose();
    fireEvent.change(field, { target: { files: [new File(["ERMHDR\t23.12"], "plan.xer")] } });
    await settle();
    expect(screen.getByText("Opening plan.xer…")).toBeTruthy();
    // The open is under way: neither the box nor the Menu starts another pick.
    choose();
    openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Open a schedule…" }));
    expect(clicks).toBe(1);
    finish();
    await settle();
    expect(screen.getByText("Opened plan.xer.")).toBeTruthy();
  });

  it("goes once a schedule opens from the Menu", async () => {
    await shown(true);
    openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: "Open the sample" }));
    await settle();
    expect(screen.getByText("Opened the sample.")).toBeTruthy();
    expect(box()).toBeNull();
  });

  it("isn't there when serve was given a schedule", async () => {
    await shown(false);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.querySelector(".open-box")).toBeNull();
  });
});
