// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { Api } from "../api";
import { golden } from "../api/schemas/golden";
import { Start } from "./Start";

afterEach(cleanup);

interface Asked {
  url: string;
  method: string;
  body: unknown;
}

/**
 * A server whose start screen is `showing`, recording requests; opening a
 * file named `refused.xer` is refused as not a schedule.
 */
const RECENT = [
  { location: "/work/plant.tfdb", name: "plant.tfdb", kind: "store", found: true },
  { location: "/work/old/gone.xer", name: "gone.xer", kind: "file", found: false },
  { location: "/work/plan.xer", name: "plan.xer", kind: "file", found: true },
];

function serving(showing: boolean, recent: typeof RECENT = []): { api: Api; asked: Asked[] } {
  const asked: Asked[] = [];
  const api = new Api("token", (url, init) => {
    asked.push({ url: String(url), method: init?.method ?? "GET", body: init?.body });
    if (String(url) === "/api/1/start") {
      const state = { schema: "totalfloat.start/1", showing, opens_files: true, recent };
      return Promise.resolve(new Response(JSON.stringify(state), { status: 200 }));
    }
    if (String(url).includes("refused.xer")) {
      const error = {
        schema: "totalfloat.error/1",
        error: {
          code: "not-a-schedule",
          message: "refused.xer can't be opened: it isn't an XER file or an MS Project XML file",
          hint: "pick a Primavera P6 .xer export, or a file saved from MS Project as XML",
        },
      };
      return Promise.resolve(new Response(JSON.stringify(error), { status: 422 }));
    }
    return Promise.resolve(new Response(JSON.stringify(golden["summary-1"]), { status: 200 }));
  });
  return { api, asked };
}

function pick(name: string): File {
  const file = new File(["ERMHDR\t23.12"], name);
  fireEvent.change(screen.getByLabelText("Schedule file"), { target: { files: [file] } });
  return file;
}

describe("the start screen", () => {
  it("opens a file picked in the page, then shows the app", async () => {
    const { api, asked } = serving(true);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    await screen.findByRole("button", { name: "Open a schedule…" });
    expect(screen.queryByText("the app")).toBeNull();
    const file = pick("plan.xer");
    await screen.findByText("the app");
    const sent = asked.find((a) => a.url.startsWith("/api/1/start/open"));
    expect(sent?.url).toBe("/api/1/start/open?name=plan.xer");
    expect(sent?.method).toBe("POST");
    expect(sent?.body).toBe(file);
  });

  it("opens the sample", async () => {
    const { api, asked } = serving(true);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Open the sample" }));
    await screen.findByText("the app");
    expect(asked.some((a) => a.url === "/api/1/start/sample" && a.method === "POST")).toBe(true);
  });

  it("says why a file wasn't opened, and stays", async () => {
    const { api } = serving(true);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    await screen.findByRole("button", { name: "Open a schedule…" });
    pick("refused.xer");
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("it isn't an XER file or an MS Project XML file");
    expect(alert.textContent).toContain("pick a Primavera P6 .xer export");
    expect(screen.queryByText("the app")).toBeNull();
    expect(screen.getByRole("button", { name: "Open a schedule…" })).toHaveProperty("disabled", false);
  });

  it("lists the schedules opened lately and opens one", async () => {
    const { api, asked } = serving(true, RECENT);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    const list = await screen.findByRole("region", { name: "Opened lately" });
    const entries = Array.from(list.querySelectorAll("button"));
    expect(entries.map((b) => b.textContent)).toEqual([
      "plant.tfdbhistory, takes changes",
      "gone.xernot found",
      "plan.xerread-only",
    ]);
    expect(entries.map((b) => b.disabled)).toEqual([false, true, false]);
    expect(entries[0].title).toBe("/work/plant.tfdb");
    fireEvent.click(entries[0]);
    await screen.findByText("the app");
    const sent = asked.find((a) => a.url === "/api/1/start/recent");
    expect(sent?.method).toBe("POST");
    expect(JSON.parse(String(sent?.body))).toEqual({ location: "/work/plant.tfdb" });
  });

  it("shows no list when nothing was opened lately", async () => {
    const { api } = serving(true);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    await screen.findByRole("button", { name: "Open a schedule…" });
    expect(screen.queryByRole("region", { name: "Opened lately" })).toBeNull();
  });

  it("shows the app at once when serve was given a schedule", async () => {
    const { api } = serving(false);
    render(
      <Start api={api}>
        <p>the app</p>
      </Start>,
    );
    await screen.findByText("the app");
    expect(screen.queryByRole("button", { name: "Open a schedule…" })).toBeNull();
  });
});
