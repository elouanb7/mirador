// The scenes of the Linear page (see ../scenes.mjs). Linear is never called: `fakeLinear` runs in
// the page and answers as the core would, in the shapes of `src/linear/types.ts` (that
// src-tauri/src/linear.rs checks), on invented issues. A change shows at once with a new state, as
// the core's does; `slow` is the time Linear takes to answer.
import { SESSIONS } from "../world.mjs";

/** Runs in the page: it must not name anything outside itself. */
function fakeLinear({
  sessions,
  connected = true,
  organizations = 1,
  empty = false,
  error = null,
  refuses = [],
  slow = 60,
  reading = [],
}) {
  const STATES = [
    ["backlog:backlog", "Backlog", "backlog", "#bec2c8"],
    ["unstarted:todo", "Todo", "unstarted", "#8a8f98"],
    ["started:in progress", "In Progress", "started", "#f2c94c"],
    ["started:in review", "In Review", "started", "#4cb782"],
    ["completed:done", "Done", "completed", "#5e6ad2"],
    ["canceled:canceled", "Canceled", "canceled", "#95a2b3"],
  ];
  const TEAMS = {
    POR: {
      id: "team-por",
      name: "Portail",
      color: "#5e6ad2",
      organization: "Atelier Nord",
      project: ["Portail client", "#26b5ce"],
    },
    STU: { id: "team-stu", name: "Studio", color: "#bb87fc", organization: "Atelier Nord", project: null },
    // Without « In Review ».
    CAR: { id: "team-car", name: "Carnet", color: "#4cb782", organization: "Perso", project: null },
  };
  const LABELS = {
    Bug: "#eb5757",
    Fonctionnalité: "#bb87fc",
    Amélioration: "#4ea7fc",
    claude: "#26b5ce",
    i18n: "#4cb782",
    Design: "#f2c94c",
    Accessibilité: "#5e6ad2",
    Performance: "#f2994a",
    Documentation: "#95a2b3",
  };
  const PEOPLE = {
    me: { id: "me", name: "Alex Martin", initials: "AM", color: "#5e6ad2" },
    camille: { id: "camille", name: "Camille Durand", initials: "CD", color: "#26a269" },
    noe: { id: "noe", name: "Noé Lefèvre", initials: "NL", color: "#d9730d" },
  };
  const PRIORITIES = [
    ["none", null],
    ["urgent", "Urgente"],
    ["high", "Haute"],
    ["medium", "Moyenne"],
    ["low", "Basse"],
  ];
  const wait = (time) => new Promise((done) => setTimeout(done, time));

  // team, number, title, state, assignee, priority, labels, more
  const ISSUES = [
    ["POR", 133, "Traduire les courriels du portail en anglais", 0, null, 0, ["i18n"]],
    [
      "STU",
      58,
      "Exporter une planche en PDF avec ses annotations",
      0,
      "camille",
      4,
      ["Fonctionnalité"],
      { workspace: null, route: "Workspace à choisir" },
    ],
    [
      "POR",
      142,
      "Afficher le retard d’une tournée sur la carte",
      1,
      "me",
      1,
      ["claude", "Bug"],
      { due: "En retard, 3 décembre", overdue: true },
    ],
    [
      "POR",
      139,
      "Arrondir les totaux au centime près sur la facture et sur le relevé mensuel, avec le même calcul des deux côtés",
      1,
      "me",
      2,
      ["Bug", "Fonctionnalité", "Accessibilité", "Performance"],
      { due: "Pour le 28 décembre" },
    ],
    ["STU", 61, "Garder la dernière couleur choisie d’une planche à l’autre", 1, "me", 3, [], { workspace: "studio" }],
    [
      "POR",
      137,
      "Prévenir le client dès que sa tournée part",
      1,
      "noe",
      4,
      ["Fonctionnalité", "Amélioration", "Design"],
    ],
    ["CAR", 12, "Ranger les notes de réunion par client", 1, null, 0, []],
    [
      "POR",
      128,
      "Rechercher un client sans tenir compte des accents",
      2,
      "me",
      2,
      ["Amélioration"],
      { session: "search", state: "review", status: "À relire" },
    ],
    [
      "STU",
      55,
      "Thème sombre du studio",
      2,
      "camille",
      3,
      ["Design"],
      { workspace: "studio", session: "studio", state: "running", status: "En cours", due: "Pour demain" },
    ],
    [
      "POR",
      120,
      "Page de connexion du portail",
      3,
      "me",
      3,
      ["Fonctionnalité"],
      { pull: 214, status: "PR #214 à relire" },
    ],
    ["POR", 117, "Mettre en veille la carte la nuit", 4, "camille", 0, []],
    ["CAR", 9, "Importer les notes depuis le CSV", 4, "me", 4, ["Fonctionnalité"]],
    ["POR", 98, "Synchroniser les plannings avec l’ancien outil", 5, null, 0, []],
  ];
  const urlOf = (key) => `https://linear.app/atelier-nord/issue/${key}`;
  const columnsOf = (team) => STATES.map(([key]) => key).filter((key) => team !== "CAR" || key !== "started:in review");
  const place = (issue, [column, stateLabel, stateKind, stateColor]) =>
    Object.assign(issue, { column, stateLabel, stateKind, stateColor });
  const setPriority = (issue, scale) =>
    Object.assign(issue, { priority: PRIORITIES[scale][0], priorityLabel: PRIORITIES[scale][1], urgent: scale === 1 });

  let ids = null;
  /** The bench's own workspaces, by name. */
  const workspaces = async () => {
    if (ids) return ids;
    const state = await window.__TAURI_INTERNALS__.invoke("get_state");
    ids = Object.fromEntries(state.workspaces.map((w) => [w.name, w]));
    return ids;
  };
  const issueOf = ([team, number, title, state, assignee, scale, labels, more = {}]) => {
    const { workspace = team === "CAR" ? "carnet" : "portail" } = more;
    const known = workspace === null ? null : (ids[workspace] ?? null);
    const key = `${team}-${number}`;
    const issue = {
      id: `issue-${key}`,
      identifier: key,
      title,
      url: urlOf(key),
      workspaceId: known?.id ?? null,
      workspaceName: known?.name ?? null,
      routeLabel: more.route ?? (TEAMS[team].project ? "Projet Portail client" : `Équipe ${team}`),
      choices: known
        ? []
        : ["studio"].flatMap((name) => (ids[name] ? [{ id: ids[name].id, name, client: ids[name].client }] : [])),
      sessionId: more.session ? sessions[more.session] : null,
      sessionState: more.state ?? null,
      statusLabel: more.status ?? null,
      pullRequestUrl: more.pull ? `https://github.com/atelier-nord/portail/pull/${more.pull}` : null,
      teamName: TEAMS[team].name,
      teamKey: team,
      teamColor: TEAMS[team].color,
      projectName: TEAMS[team].project?.[0] ?? null,
      projectColor: TEAMS[team].project?.[1] ?? null,
      organizationName: organizations > 1 ? TEAMS[team].organization : null,
      assignee: assignee ? PEOPLE[assignee] : null,
      labels: labels.map((name) => ({ name, color: LABELS[name] })),
      dueLabel: more.due ?? null,
      overdue: more.overdue ?? false,
      updatedLabel: "il y a 2 h",
      canLaunch: state < 4 && !more.session && !more.pull,
      columns: columnsOf(team),
    };
    return setPriority(place(issue, STATES[state]), scale);
  };

  let issues = null;
  let connections = ["Atelier Nord", "Perso"].slice(0, connected ? organizations : 0).map((name) => ({
    id: `org-${name}`,
    name,
    label: "Clé enregistrée pour Alex Martin.",
    error: null,
  }));
  let syncing = false;
  const read = async () => {
    await workspaces();
    issues ??= empty ? [] : ISSUES.map(issueOf);
    return issues;
  };
  /** The core tells of a change with a new state. */
  const tell = async () => {
    const payload = await window.__TAURI_INTERNALS__.invoke("get_state");
    await window.__TAURI_INTERNALS__.invoke("plugin:event|emit", { event: "state", payload });
  };
  const find = async (id) => {
    const found = (await read()).find((issue) => issue.id === id);
    if (!found) throw "Issue introuvable : une nouvelle lecture de Linear peut la ramener.";
    return found;
  };
  /** At once, then Linear answers: back as it was when it refuses. */
  const change = async (id, kind, apply) => {
    const issue = await find(id);
    const before = { ...issue };
    const swap = (next) => (issues = issues.map((one) => (one.id === id ? next : one)));
    swap(apply({ ...issue }));
    await tell();
    await wait(slow);
    if (!refuses.includes(kind)) return null;
    swap(before);
    await tell();
    throw `${issue.identifier} n’a pas changé : Linear ne répond pas.`;
  };
  const option = (id, title, more = {}) => ({
    id,
    title,
    detail: null,
    section: null,
    color: null,
    initials: null,
    selected: false,
    ...more,
  });
  const section = (name) => (organizations > 1 ? name : null);
  const people = () => [
    option("me", "Moi", { initials: "AM", color: PEOPLE.me.color }),
    ...["camille", "noe"].map((id) =>
      option(id, PEOPLE[id].name, {
        initials: PEOPLE[id].initials,
        color: PEOPLE[id].color,
        section: section("Atelier Nord"),
      }),
    ),
  ];
  const facet = (kind, title, all, several, chosen, options) => {
    const picked = options.filter((o) => chosen.includes(o.id));
    return {
      kind,
      title,
      active: chosen.length > 0,
      label: picked.length === 0 ? all : picked.length === 1 ? picked[0].title : `${picked.length} ${several}`,
      options: options.map((o) => ({ ...o, selected: chosen.includes(o.id) })),
    };
  };
  const facets = (shown) => [
    ...(organizations > 1
      ? [
          facet("organization", "Workspace Linear", "Tous les workspaces Linear", "workspaces", shown.organizations, [
            option("Atelier Nord", "Atelier Nord"),
            option("Perso", "Perso"),
          ]),
        ]
      : []),
    facet(
      "team",
      "Équipe",
      "Toutes les équipes",
      "équipes",
      shown.teams,
      Object.entries(TEAMS).map(([key, team]) =>
        option(key, team.name, { detail: key, color: team.color, section: section(team.organization) }),
      ),
    ),
    facet("project", "Projet", "Tous les projets", "projets", shown.projects, [
      option("Portail client", "Portail client", { color: "#26b5ce", section: section("Atelier Nord") }),
      option("none", "Sans projet"),
    ]),
    facet("label", "Label", "Tous les labels", "labels", shown.labels, [
      ...Object.entries(LABELS).map(([name, color]) => option(name, name, { color })),
      option("none", "Sans label"),
    ]),
    facet("assignee", "Assignation", "Toutes les assignations", "personnes", shown.assignees, [
      people()[0],
      option("none", "Sans assignation"),
      ...people().slice(1),
    ]),
  ];
  const holds = (issue, shown) =>
    (shown.teams.length === 0 || shown.teams.includes(issue.teamKey)) &&
    (shown.organizations.length === 0 || shown.organizations.includes(TEAMS[issue.teamKey].organization)) &&
    (shown.projects.length === 0 || shown.projects.includes(issue.projectName ?? "none")) &&
    (shown.labels.length === 0 || issue.labels.some((label) => shown.labels.includes(label.name))) &&
    (shown.assignees.length === 0 || shown.assignees.includes(issue.assignee?.id ?? "none")) &&
    `${issue.identifier} ${issue.title}`.toLowerCase().includes(shown.search.trim().toLowerCase());
  const RANKS = ["urgent", "high", "medium", "low", "none"];
  const toLaunch = (issue) => issue.canLaunch && issue.assignee?.id === "me";

  const detailOf = (issue) => {
    const related = (key, title, state) => ({
      id: `issue-${key}`,
      identifier: key,
      title,
      url: urlOf(key),
      stateLabel: STATES[state][1],
      stateKind: STATES[state][2],
      stateColor: STATES[state][3],
    });
    const bare = {
      issue,
      description: "",
      createdLabel: "Créée le 2 décembre",
      updatedLabel: "Modifiée il y a 2 h",
      parent: null,
      children: [],
      comments: [],
      moreComments: false,
      attachments: [],
    };
    if (issue.identifier !== "POR-142") return bare;
    return {
      ...bare,
      createdLabel: "Créée le 2 décembre par Camille Durand",
      description: [
        "Une tournée en retard se voit aujourd’hui dans le tableau, pas sur la **carte** : l’équipe ne la repère qu’en appelant le chauffeur.",
        "## À faire",
        "- la ligne d’une tournée en retard passe en rouge\n- son retard, en minutes, dans la bulle (`delayMinutes`)\n- rien de plus pour celles qui sont à l’heure",
        "![Maquette de la carte](https://uploads.linear.app/atelier/maquette.png)",
        "Le calcul est déjà dans l’API, voir [la page du suivi](https://example.com/suivi).",
      ].join("\n\n"),
      parent: related("POR-101", "Suivi des tournées en direct", 2),
      children: [
        related("POR-143", "Retard d’une tournée dans l’API", 4),
        related("POR-144", "Couleurs de la carte pour les daltoniens", 1),
      ],
      attachments: [
        {
          title: "Retard des tournées sur la carte",
          subtitle: "#221, ouverte",
          url: "https://github.com/atelier-nord/portail/pull/221",
        },
        { title: "Maquette de la carte", subtitle: null, url: "https://example.com/maquette" },
      ],
      moreComments: true,
      comments: [
        {
          id: "c1",
          author: PEOPLE.camille,
          atLabel: "3 décembre",
          body: "Le client demande surtout le **nombre de minutes** : la couleur seule ne suffit pas.",
        },
        {
          id: "c2",
          author: PEOPLE.noe,
          atLabel: "il y a 2 h",
          body: "L’API renvoie déjà `delayMinutes`, c’est la carte qui ne le lit pas.",
        },
      ],
    };
  };
  const menus = (scale, assignee) => ({
    priorities: ["Sans priorité", "Urgente", "Haute", "Moyenne", "Basse"].map((title, id) =>
      option(String(id), title, { selected: id === scale }),
    ),
    assignees: [option("none", "Sans assignation"), ...people()].map((o) => ({
      ...o,
      section: null,
      selected: o.id === assignee,
    })),
  });
  /** The core's keys, Linear's as the fake one has it. */
  const apiKeys = async () => {
    const headers = { "x-mirador-bench": "1", "content-type": "application/json" };
    const keys = await (await fetch("/bench/invoke/api_keys", { method: "POST", headers, body: "{}" })).json();
    const saved = connections.length > 0;
    return keys.map((key) =>
      key.kind === "linear" ? { ...key, saved, status: saved ? "Enregistrée." : key.status } : key,
    );
  };
  /** What `linear_workspace_settings` keeps, by workspace. */
  const links = {};
  let created = 0;

  return {
    api_keys: apiKeys,
    linear_page: async ({ shown }) => {
      const all = await read();
      const found = all.filter((issue) => holds(issue, shown));
      if (shown.sort === "priority") found.sort((a, b) => RANKS.indexOf(a.priority) - RANKS.indexOf(b.priority));
      const isConnected = connections.length > 0;
      return {
        board: {
          connected: isConnected,
          subtitle: !isConnected ? "Issues de Linear." : syncing ? "Lecture de Linear…" : "Issues lues il y a 2 min.",
          error,
          syncing,
          columns: !isConnected
            ? []
            : STATES.filter(([key]) => !shown.hiddenColumns.includes(key)).map(([key, title, kind, color]) => {
                const own = found.filter((issue) => issue.column === key);
                const loading = reading.includes(key);
                const emptyLabel = loading
                  ? "Lecture…"
                  : shown.search
                    ? `Aucune issue pour « ${shown.search} ».`
                    : facets(shown).some((f) => f.active)
                      ? "Aucune issue avec ces filtres."
                      : "Aucune issue.";
                return { key, title, kind, color, emptyLabel, issues: loading ? [] : own, more: false, loading };
              }),
          columnOptions: !isConnected
            ? []
            : STATES.map(([key, title, kind, color]) => ({
                key,
                title,
                kind,
                color,
                shown: !shown.hiddenColumns.includes(key),
              })),
          toLaunchCount: isConnected ? all.filter(toLaunch).length : 0,
          facets: isConnected ? facets(shown) : [],
          sorts: [
            ["updated", "Dernière modification"],
            ["priority", "Priorité"],
            ["dueDate", "Échéance"],
            ["team", "Équipe"],
          ].map(([sort, title]) => ({ sort, title })),
          emptyTitle: "Aucune clé Linear enregistrée.",
          emptyMessage: "Une clé personnelle Linear affiche ici les issues de son workspace, à lancer avec Claude.",
        },
        assigned: isConnected
          ? all.filter(toLaunch).sort((a, b) => RANKS.indexOf(a.priority) - RANKS.indexOf(b.priority))
          : [],
        key: {
          state: isConnected ? "present" : "absent",
          label: isConnected ? `Connecté à ${connections.map((c) => c.name).join(" et ")}.` : "Aucune clé enregistrée.",
          error: null,
        },
        connections,
      };
    },
    refresh_linear: async () => {
      syncing = true;
      await tell();
    },
    load_more_linear: () => null,
    move_linear_issue: ({ issueId, column }) =>
      change(issueId, "move", (issue) =>
        place(
          issue,
          STATES.find(([key]) => key === column),
        ),
      ),
    set_linear_priority: ({ issueId, priority }) =>
      change(issueId, "priority", (issue) => setPriority(issue, Number(priority))),
    assign_linear_issue: ({ issueId, assignee }) =>
      change(issueId, "assign", (issue) => Object.assign(issue, { assignee: PEOPLE[assignee] ?? null })),
    linear_issue_detail: async ({ issueId }) => {
      if (refuses.includes("detail")) throw "Linear ne répond pas : la connexion a échoué.";
      await wait(slow);
      await read();
      if (issueId === "issue-POR-101") {
        const parent = {
          ...issues[2],
          id: issueId,
          identifier: "POR-101",
          title: "Suivi des tournées en direct",
          url: urlOf("POR-101"),
          priority: "none",
          priorityLabel: null,
          labels: [],
          dueLabel: null,
        };
        return detailOf(place(parent, STATES[2]));
      }
      return detailOf(await find(issueId));
    },
    linear_issue_choices: async ({ issueId }) => {
      const issue = (await read()).find((one) => one.id === issueId);
      if (!issue) return { priorities: [], assignees: [] };
      return menus(
        PRIORITIES.findIndex(([name]) => name === issue.priority),
        issue.assignee?.id ?? "none",
      );
    },
    linear_issue_task: async ({ issueId }) => {
      const issue = await find(issueId);
      return {
        issueId,
        identifier: issue.identifier,
        title: issue.title,
        request: `Traite l’issue Linear ${issue.identifier} : ${issue.title}\n\n${issue.url}`,
        workspaceId: issue.workspaceId,
        branch: `alex/${issue.identifier.toLowerCase()}`,
      };
    },
    linear_new_issue_choices: async ({ team }) => ({
      teams: empty
        ? []
        : Object.entries(TEAMS).map(([key, one]) =>
            option(one.id, `${one.name} (${key})`, {
              color: one.color,
              section: section(one.organization),
              selected: one.id === (team ?? "team-por"),
            }),
          ),
      ...menus(0, "me"),
    }),
    linear_new_issue_projects: async ({ team }) =>
      team === "team-por"
        ? [
            option("project-1", "Portail client", { color: "#26b5ce", selected: true }),
            option("project-2", "Refonte des courriels", { color: "#eb5757" }),
          ]
        : [],
    create_linear_issue: async ({ issue }) => {
      await wait(slow);
      if (refuses.includes("create")) throw "Issue non créée : Linear ne répond pas.";
      await read();
      created += 1;
      const key = Object.keys(TEAMS).find((one) => TEAMS[one].id === issue.team);
      const view = issueOf([
        key,
        150 + created,
        issue.title,
        1,
        issue.assignee === "none" ? null : issue.assignee,
        Number(issue.priority),
        [],
      ]);
      issues = [view, ...issues];
      return view;
    },
    save_linear_key: async ({ key }) => {
      await wait(slow);
      if (refuses.includes("key")) throw "Linear refuse cette clé.";
      if (!key.startsWith("lin_")) throw "Une clé personnelle Linear commence par « lin_api_ ».";
      connections = [
        { id: "org-Atelier Nord", name: "Atelier Nord", label: "Clé enregistrée pour Alex Martin.", error: null },
      ];
      await tell();
      return "Connecté à Atelier Nord.";
    },
    remove_linear_key: async ({ id }) => {
      connections = connections.filter((connection) => connection.id !== id);
      await tell();
    },
    linear_workspace_settings: ({ workspaceId }) => {
      const link = links[workspaceId] ?? { organization: "", team: "", project: "", label: "" };
      const org = "org-Atelier Nord";
      const linkOf = (team, title) => ({
        organization: org,
        section: "Atelier Nord",
        team,
        title,
        selected: link.organization === org && link.team === team,
      });
      const teams = [linkOf("", "Toutes les équipes"), linkOf("POR", "Portail (POR)"), linkOf("STU", "Studio (STU)")];
      const chosen = teams.find((one) => one.selected);
      return {
        workspaceId,
        ...link,
        linked: Boolean(chosen),
        links: teams,
        linkLabel: chosen ? `Atelier Nord, ${chosen.team ? chosen.title : "toutes les équipes"}` : "Rien",
        projectLabel: link.project || "Tous les projets",
        projects: ["Portail client", "Refonte des courriels"].map((name) => ({
          organization: org,
          section: "Atelier Nord",
          name,
          selected: link.project === name,
        })),
        labelPlaceholder: "claude",
      };
    },
    set_linear_workspace_settings: async ({ workspaceId, organization, team, project, label }) => {
      links[workspaceId] = { organization, team, project, label };
      await tell();
    },
  };
}

/** The answers of a page that starts afresh: what it keeps (layout, filters) is shared by the scenes. */
export const linear = (options = {}) =>
  `(localStorage.removeItem("mirador.linear.shown"), localStorage.removeItem("mirador.linear.layout"),
  (${fakeLinear})(${JSON.stringify({ sessions: SESSIONS, ...options })}))`;

const card = (key) => `[data-issue="issue-${key}"]`;
const column = (key) => `[data-column="${key}"]`;
const query = (css) => `document.querySelector(${JSON.stringify(css)})`;
const count = (css) => `document.querySelectorAll(${JSON.stringify(css)}).length`;
/** The arguments of the last call of a command. */
const called = (command) => `window.benchCalls.filter(([name]) => name === "${command}").at(-1)?.[1]`;
const says = (css, text) => `${query(css)}?.innerText.includes(${JSON.stringify(text)})`;

const toBoard = async (view) => {
  await view.click("Linear");
  await view.until(query(card("POR-142")), "the issues");
};
const toList = async (view) => {
  await toBoard(view);
  await view.click("Liste");
  await view.until(query(".mi-linear-list"), "the list");
};
const toDetail = async (view) => {
  await toBoard(view);
  await view.click(`css=${card("POR-142")}`);
  await view.until(says(".mi-linear-panel", "Le client demande surtout"), "the comments");
  // It has slid in.
  await view.sleep(300);
};
const NEW = ".mi-linear-panel.is-new";
const toNewIssue = async (view) => {
  if (!(await view.evaluate(`Boolean(${query(".mi-linear")})`))) await toBoard(view);
  await view.click("Nouvelle issue");
  await view.until(says(NEW, "Portail client"), "the project of the team");
  // It has slid in.
  await view.sleep(300);
};
/** Where the words of buttons are, one a line. */
const LAYOUT_WORDS = ".mi-linear > .mi-bar button, .mi-linear-controls button";
const places = (view, css) =>
  view.evaluate(`[...document.querySelectorAll(${JSON.stringify(css)})].map((button) => {
    const words = document.createRange();
    words.selectNodeContents(button);
    const [at, box] = [words.getBoundingClientRect(), button.getBoundingClientRect()];
    return [button.innerText.trim() || button.title, at.x, at.y, at.width, box.x, box.y, box.width].join(" ");
  }).join("\\n")`);
const sameLeft = async (view, css) => {
  const lefts = await view.evaluate(
    `[...new Set([...document.querySelectorAll(${JSON.stringify(css)})].map((e) => e.getBoundingClientRect().left))].join(" ")`,
  );
  if (lefts.split(" ").length !== 1 || lefts === "") throw new Error(`${css} start at ${lefts}`);
};
const sameMiddle = async (view, css) => {
  const middles = await view.evaluate(
    `[...new Set([...document.querySelectorAll(${JSON.stringify(css)})].map((e) => {
      const box = e.getBoundingClientRect();
      return box.left + box.width / 2;
    }))].join(" ")`,
  );
  if (middles.split(" ").length !== 1) throw new Error(`${css} are centered on ${middles}`);
};
/** Nothing sticks out of the window, nor of the page. */
const fits = async (view) => {
  const wide = await view.evaluate(`(() => {
    const end = window.innerWidth + 1;
    if (document.documentElement.scrollWidth > end) return "the page scrolls sideways";
    const out = [...document.querySelectorAll(".mi-bar *, .mi-linear-controls *, .mi-linear-row, .mi-linear-row *, .mi-linear-panel *")]
      .filter((e) => e.getBoundingClientRect().right > end);
    return out.length ? "out of the window: " + out.map((e) => e.className || e.tagName).slice(0, 5).join(", ") : "";
  })()`);
  if (wide) throw new Error(wide);
};

export const SCENES = [
  {
    name: "linear-board",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.until(`${count("[data-column]")} === 6`, "a column per state");
      await view.until(`${count(`${column("unstarted:todo")} [data-issue]`)} === 5`, "the issues to do");
      await fits(view);
    },
  },
  {
    name: "linear-list",
    answers: linear(),
    play: async (view) => {
      await toList(view);
      await fits(view);
    },
  },
  {
    name: "linear-narrow-board",
    width: 760,
    height: 700,
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await fits(view);
    },
  },
  {
    name: "linear-narrow-list",
    width: 760,
    height: 700,
    answers: linear(),
    play: async (view) => {
      await toList(view);
      await fits(view);
    },
  },
  {
    name: "linear-narrow-detail",
    width: 760,
    height: 700,
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await fits(view);
    },
  },
  {
    name: "linear-wide-board",
    width: 2200,
    height: 1100,
    answers: linear({ organizations: 2 }),
    play: async (view) => {
      await toBoard(view);
      await fits(view);
    },
  },
  {
    name: "linear-wide-list",
    width: 2200,
    height: 1100,
    schemes: ["light"],
    answers: linear({ organizations: 2 }),
    play: async (view) => {
      await toList(view);
      await fits(view);
    },
  },
  {
    name: "linear-detail",
    height: 980,
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await fits(view);
    },
  },
  {
    name: "linear-detail-end",
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await view.evaluate(`${query(".mi-linear-panel-page")}.scrollTo(0, 9999)`);
      // An image is not fetched by the page: it opens in the browser.
      await view.until(`!${query(".mi-linear-panel img")}`, "no remote image");
    },
  },
  {
    name: "linear-detail-parent",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await view.click("css=.mi-linear-panel-head .mi-linear-line");
      await view.until(says(".mi-linear-panel-title", "Suivi des tournées en direct"), "the parent issue");
      await view.click("Issue précédente");
      await view.until(says(".mi-linear-panel-title", "Afficher le retard"), "the issue it came from");
      await view.press("Escape");
      await view.until(`!${query(".mi-linear-panel")}`, "the detail closed");
      await view.until(`document.activeElement?.dataset.issue === "issue-POR-142"`, "the focus back on the card");
      await view.press("ArrowDown");
    },
  },
  {
    name: "linear-detail-error",
    schemes: ["light"],
    answers: linear({ refuses: ["detail"] }),
    play: async (view) => {
      await toBoard(view);
      await view.click(`css=${card("POR-120")}`);
      await view.until(says(".mi-linear-panel", "Linear ne répond pas"), "the error");
    },
  },
  {
    name: "linear-priority",
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await view.click("css=.mi-linear-panel [title='Changer la priorité dans Linear']");
      await view.click("Moyenne");
      await view.until(`${called("set_linear_priority")}?.priority === "3"`, "the priority changed");
      await view.until(says(".mi-linear-panel .mi-linear-properties", "Moyenne"), "the new priority");
      await view.click("css=.mi-linear-panel [title^='Assigner']");
      await view.until(query(".mi-choices-bubble"), "the people");
    },
  },
  {
    name: "linear-assign-refused",
    schemes: ["dark"],
    answers: linear({ refuses: ["assign"] }),
    play: async (view) => {
      await toDetail(view);
      await view.click("css=.mi-linear-panel [title^='Assigner']");
      await view.click("Camille Durand");
      await view.until(`${called("assign_linear_issue")}?.assignee === "camille"`, "the assignee sent");
      await view.until(says("body", "POR-142 n’a pas changé"), "the refusal");
      await view.until(says(".mi-linear-panel .mi-linear-properties", "Alex Martin"), "who had it");
    },
  },
  {
    name: "linear-state",
    schemes: ["light"],
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await view.click("css=.mi-linear-panel [title='Changer l’état dans Linear']");
      await view.until(`${count(".mi-choice")} === 5`, "the other states");
    },
  },
  {
    name: "linear-drag",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.drag(`css=${card("POR-142")} .mi-linear-card-title`, `css=${card("STU-55")}`);
      await view.until(query(`${column("started:in progress")}.is-over`), "the column lit");
    },
  },
  {
    name: "linear-dropped",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      const { drop } = await view.drag(`css=${card("POR-142")} .mi-linear-card-title`, `css=${card("STU-55")}`);
      await drop();
      await view.until(`${called("move_linear_issue")}?.column === "started:in progress"`, "the state sent");
      await view.until(query(`${column("started:in progress")} ${card("POR-142")}`), "the card in its new column");
      await view.until(`!${query(".mi-linear-carried")}`, "the copy gone");
      // The release of the drag opens nothing.
      await view.until(`!${query(".mi-linear-panel")}`, "no detail");
    },
  },
  {
    name: "linear-drag-refused",
    width: 1500,
    schemes: ["light"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      const { drop } = await view.drag(`css=${card("CAR-12")} .mi-linear-card-title`, `css=${card("POR-120")}`);
      await view.until(query(`${column("started:in review")}.is-refused`), "a state its team does not have");
      void drop;
    },
  },
  {
    name: "linear-move-refused",
    schemes: ["dark"],
    answers: linear({ refuses: ["move"], slow: 400 }),
    play: async (view) => {
      await toBoard(view);
      const { drop } = await view.drag(`css=${card("POR-142")} .mi-linear-card-title`, `css=${card("STU-55")}`);
      await drop();
      await view.until(query(`${column("started:in progress")} ${card("POR-142")}`), "moved at once");
      await view.until(says("body", "POR-142 n’a pas changé"), "the refusal");
      await view.until(query(`${column("unstarted:todo")} ${card("POR-142")}`), "the card back");
    },
  },
  {
    name: "linear-list-drag",
    schemes: ["dark"],
    height: 1000,
    answers: linear(),
    play: async (view) => {
      await toList(view);
      await view.drag(`css=${card("POR-139")} .mi-linear-row-title`, `css=${card("STU-55")} .mi-linear-row-title`);
      await view.until(query(`${column("started:in progress")}.is-over`), "the state lit");
    },
  },
  {
    name: "linear-menu",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.rightClick(`css=${card("STU-61")}`);
      await view.until(query(".mi-linear-menu"), "the menu");
    },
  },
  {
    name: "linear-menu-move",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.rightClick(`css=${card("STU-61")}`);
      // « Voir le détail », « Lancer avec Claude », Backlog, In Progress.
      for (let i = 0; i < 4; i++) await view.press("ArrowDown");
      await view.press("Enter");
      await view.until(`${called("move_linear_issue")}?.column === "started:in progress"`, "moved by the keyboard");
      await view.until(query(`${column("started:in progress")} ${card("STU-61")}`), "the card in its new column");
    },
  },
  {
    name: "linear-filter",
    answers: linear({ organizations: 2 }),
    play: async (view) => {
      await toBoard(view);
      await view.click("css=.mi-linear-pill-button[aria-label^='Label']");
      await view.click("Bug");
      await view.click("Design");
      await view.until(`${count("[data-issue]")} === 4`, "the issues with these labels");
    },
  },
  {
    name: "linear-filtered",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click("css=.mi-linear-pill-button[aria-label^='Assignation']");
      await view.click("Moi");
      await view.press("Escape");
      await view.until(`!${query(".mi-choices-bubble")}`, "the bubble closed");
      await view.press("f", { ctrl: true });
      await view.type("por");
      await view.until(`${called("linear_page")}?.shown.search === "por"`, "the search asked");
      // « Importer les notes » too.
      await view.until(`${count("[data-issue]")} === 5`, "the issues found");
      await view.click("css=.mi-linear-pill-button[aria-label^='Colonnes']");
      await view.click("Backlog");
      await view.click("Canceled");
      await view.until(`${count("[data-column]")} === 4`, "two columns less");
      await view.press("Escape");
    },
  },
  {
    name: "linear-nothing-found",
    schemes: ["light"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click("css=.mi-linear-search input");
      await view.type("inconnu");
      await view.until(says(column("unstarted:todo"), "Aucune issue pour « inconnu »."), "no issue");
    },
  },
  {
    name: "linear-no-column",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click("css=.mi-linear-pill-button[aria-label^='Colonnes']");
      for (const name of ["Backlog", "Todo", "In Progress", "In Review", "Done", "Canceled"]) await view.click(name);
      await view.press("Escape");
      await view.until(says(".mi-linear", "Toutes les colonnes sont masquées."), "no column");
    },
  },
  {
    name: "linear-sort",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click("css=.mi-linear-pill-button[aria-label^='Trier']");
      await view.click("Priorité");
      await view.until(`${called("linear_page")}?.shown.sort === "priority"`, "the order asked");
      await view.click("css=.mi-linear-pill-button[aria-label^='Trier']");
      await view.until(query(".mi-choices-bubble"), "the orders");
    },
  },
  {
    name: "linear-workspace-choice",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click(`css=${card("STU-58")} .mi-linear-chip`);
      await view.until(query(".mi-choices-bubble"), "the workspaces");
    },
  },
  {
    name: "linear-launch",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click(`css=${card("POR-142")} .is-launch`);
      await view.until(`${called("linear_issue_task")}?.issueId === "issue-POR-142"`, "its request asked");
      await view.until(query("textarea"), "the field of a new task");
    },
  },
  {
    name: "linear-session",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click(`css=${card("POR-128")} .mi-linear-action`);
      await view.until(says("body", "Les 31 tests passent"), "its conversation");
    },
  },
  {
    name: "linear-pull-request",
    schemes: ["dark"],
    width: 1700,
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.click(`css=${card("POR-120")} .mi-linear-action`);
      await view.until(`${called("open_link")}?.target?.endsWith("/pull/214")`, "the pull request in the browser");
      await view.click("Actualiser");
      await view.until(says(".mi-bar", "Lecture de Linear…"), "Linear read again");
    },
  },
  {
    // The buttons of « Tableau » and « Liste » at the same place, their words centered in them.
    name: "linear-layouts",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      const board = await places(view, LAYOUT_WORDS);
      await view.click("Liste");
      await view.until(query(".mi-linear-list"), "the list");
      const list = await places(view, LAYOUT_WORDS);
      if (board !== list) throw new Error(`moved from the board to the list:\n${board}\n${list}`);
    },
  },
  {
    // The names on one line of their own, the marks on another, the words on a third.
    name: "linear-properties",
    height: 980,
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await sameLeft(view, ".mi-linear-property dt");
      await sameLeft(view, ".mi-linear-value-mark");
      await sameLeft(view, ".mi-linear-value-text");
      await sameMiddle(view, ".mi-linear-value-mark > *");
      await view.hover("css=.mi-linear-panel [title='Changer la priorité dans Linear']");
    },
  },
  {
    name: "linear-new",
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route d’une tournée");
      // ↩ goes on to the description, and creates nothing.
      await view.press("Enter");
      await view.type("Une page A4 par tournée :\n- l’adresse de chaque client\n- l’heure prévue");
      await view.until(
        `${query(".mi-linear-new-field:not(.is-title) textarea")}.value.endsWith("prévue")`,
        "the description",
      );
      await fits(view);
      const { top, right } = JSON.parse(await view.evaluate(`JSON.stringify(${query(NEW)}.getBoundingClientRect())`));
      if (top !== 62 || right !== 1170) throw new Error(`the panel is at ${top}, ${right}`);
    },
  },
  { name: "linear-new-blank", answers: linear(), play: (view) => toNewIssue(view) },
  {
    // Longer than the window: the words scroll, the choices and the buttons stay.
    name: "linear-new-long",
    width: 760,
    height: 620,
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.type(
        "Imprimer la feuille de route d’une tournée, avec l’adresse et l’heure prévue de chaque client, sur une page",
      );
      await view.press("Enter");
      await view.type(Array.from({ length: 24 }, (_, line) => `- le point ${line + 1} de la feuille`).join("\n"));
      await fits(view);
      await view.until(
        `(() => {
          const field = ${query(".mi-linear-new-field:not(.is-title) textarea")};
          const foot = ${query(".mi-linear-new-foot")}.getBoundingClientRect();
          return field.scrollHeight > field.clientHeight && foot.bottom <= window.innerHeight - 9;
        })()`,
        "a description that scrolls over the buttons",
      );
    },
  },
  {
    name: "linear-new-choice",
    schemes: ["light"],
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.click(`css=${NEW} [aria-label^='Équipe']`);
      await view.click("css=.mi-choice:nth-child(2)");
      await view.until(`${called("linear_new_issue_projects")}?.team === "team-stu"`, "the other team's projects");
      await view.until(says(NEW, "Sans projet"), "no project");
      await view.click(`css=${NEW} [aria-label^='Priorité']`);
      await view.until(query(".mi-choices-bubble"), "the priorities");
      // Échap closes the list, not the issue.
      await view.press("Escape");
      await view.until(`!${query(".mi-choices-bubble")} && ${query(NEW)}`, "the list closed alone");
      await view.click(`css=${NEW} [aria-label^='Priorité']`);
      await view.click("Haute");
      await view.click(`css=${NEW} [aria-label^='Assignation']`);
      await view.until(query(".mi-choices-bubble"), "the people");
    },
  },
  {
    // Closed, then opened again: what was written is there. Created: it is not.
    name: "linear-new-kept",
    schemes: ["light"],
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route");
      await view.press("Enter");
      await view.type("Une page A4 par tournée");
      await view.press("Escape");
      await view.until(`!${query(NEW)}`, "closed");
      await toNewIssue(view);
      const words = `[...document.querySelectorAll(".mi-linear-new-field textarea")].map((e) => e.value).join("|")`;
      await view.until(`${words} === "Imprimer la feuille de route|Une page A4 par tournée"`, "the draft");
      await view.press("Enter", { ctrl: true });
      await view.until(`!${query(NEW)}`, "created");
      await toNewIssue(view);
      await view.until(`${words} === "|"`, "a blank one");
    },
  },
  {
    // Beside it, the page stays usable; under it, the issue opened first is found again.
    name: "linear-new-over-detail",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toDetail(view);
      await toNewIssue(view);
      await view.press("Escape");
      await view.until(`!${query(NEW)} && ${says(".mi-linear-panel", "Le client demande")}`, "the issue under it");
      await toNewIssue(view);
    },
  },
  {
    name: "linear-new-over-chat",
    answers: linear(),
    play: async (view) => {
      await toBoard(view);
      await view.press("k", { ctrl: true });
      await view.until(query("textarea"), "the chat");
      // The page and its button are under the chat: as an alert's menu would open it.
      await view.evaluate(
        `[...document.querySelectorAll("button")].find((button) => button.innerText.trim() === "Nouvelle issue").click()`,
      );
      await view.until(`${query(NEW)}?.classList.contains("is-over-chat")`, "the panel over the chat");
      await view.until(says(NEW, "Portail client"), "the project of the team");
      await view.sleep(300);
    },
  },
  {
    name: "linear-new-created",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route");
      await view.press("Enter", { ctrl: true });
      await view.until(`${called("create_linear_issue")}?.issue.project === "project-1"`, "the issue sent");
      await view.until(says("body", "est créée dans Linear"), "the message");
      await view.until(query(card("POR-151")), "its card");
      await view.until(`document.activeElement?.innerText?.trim() === "Nouvelle issue"`, "the keyboard back");
      if (await view.evaluate(`Boolean(${called("linear_issue_task")})`)) throw new Error("launched without a click");
    },
  },
  {
    name: "linear-new-busy",
    schemes: ["dark"],
    answers: linear({ slow: 6000 }),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route");
      await view.press("Enter", { ctrl: true });
      await view.press("Enter", { ctrl: true });
      await view.press("Escape");
      await view.until(`${query(NEW)}?.getAttribute("aria-busy") === "true"`, "still there");
      const sent = await view.evaluate(`window.benchCalls.filter(([name]) => name === "create_linear_issue").length`);
      if (sent !== 1) throw new Error(`created ${sent} times`);
    },
  },
  {
    name: "linear-new-launched",
    schemes: ["dark"],
    answers: linear(),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route");
      await view.click("Créer et lancer…");
      await view.until(`${called("linear_issue_task")}?.issueId === "issue-POR-151"`, "its request asked");
      await view.until(`${query("textarea")} && !${query(NEW)}`, "the field of a new task");
    },
  },
  {
    name: "linear-new-refused",
    schemes: ["dark"],
    answers: linear({ refuses: ["create"] }),
    play: async (view) => {
      await toNewIssue(view);
      await view.type("Imprimer la feuille de route");
      await view.click("Créer l’issue");
      await view.until(says(NEW, "Issue non créée"), "the refusal");
      await view.until(`${query(`${NEW} textarea`)}.value === "Imprimer la feuille de route"`, "the words kept");
    },
  },
  {
    name: "linear-no-key",
    answers: linear({ connected: false }),
    play: async (view) => {
      await view.click("Linear");
      await view.until(says(".mi-linear", "Aucune clé Linear enregistrée."), "no key");
    },
  },
  {
    name: "linear-key",
    answers: linear({ connected: false }),
    play: async (view) => {
      await view.click("Linear");
      await view.click("Ajouter une clé Linear");
      await view.until(query(".mi-sheet input"), "the field");
      await view.type("clef-inventee");
      await view.press("Enter");
      await view.until(says(".mi-sheet", "commence par"), "the refusal");
    },
  },
  {
    name: "linear-key-saved",
    schemes: ["light"],
    answers: linear({ connected: false }),
    play: async (view) => {
      await view.click("Linear");
      await view.click("Ajouter une clé Linear");
      await view.until(query(".mi-sheet input"), "the field");
      await view.type("lin_invented");
      await view.click("css=.mi-key-save");
      await view.until(says("body", "Connecté à Atelier Nord."), "the message");
      await view.until(query(card("POR-142")), "the issues");
    },
  },
  {
    name: "linear-offline",
    answers: linear({
      error: "Linear ne répond pas : les issues affichées sont celles de la dernière lecture. Nouvel essai dans 5 min.",
    }),
    play: toBoard,
  },
  {
    name: "linear-reading",
    schemes: ["dark"],
    answers: linear({ reading: ["backlog:backlog", "started:in progress", "completed:done"] }),
    play: toBoard,
  },
  {
    name: "linear-empty",
    schemes: ["light"],
    answers: linear({ empty: true }),
    play: async (view) => {
      await view.click("Linear");
      await view.until(says(column("unstarted:todo"), "Aucune issue."), "no issue");
      await view.click("Nouvelle issue");
      await view.until(says(NEW, "Aucune équipe Linear lue"), "no team");
    },
  },
  {
    name: "linear-settings-keys",
    height: 900,
    answers: linear({ organizations: 2 }),
    play: async (view) => {
      await view.click("Réglages");
      await view.click("Clés API");
      await view.until(says("body", "Retirer"), "the keys");
    },
  },
  {
    name: "linear-settings-remove",
    schemes: ["dark"],
    answers: linear({ organizations: 2 }),
    play: async (view) => {
      await view.click("Réglages");
      await view.click("Clés API");
      await view.click("Retirer la clé de Perso");
      await view.until(query(".mi-dialog"), "the question");
      if (await view.evaluate(`Boolean(${called("remove_linear_key")})`)) throw new Error("removed without the answer");
    },
  },
  {
    name: "linear-settings-no-key",
    schemes: ["light"],
    answers: linear({ connected: false }),
    play: async (view) => {
      await view.click("Réglages");
      await view.click("Intégrations");
      await view.until(says("body", "Enregistrer une clé"), "the connection");
      await view.evaluate(
        `[...document.querySelectorAll("button")].find((button) => button.textContent.includes("Enregistrer une clé")).scrollIntoView({ block: "center" })`,
      );
    },
  },
  {
    name: "linear-workspace",
    answers: linear(),
    play: async (view) => {
      await view.click("carnet");
      await view.click("css=#workspace-linear [aria-label^='Relié']");
      await view.click("Portail (POR)");
      await view.until(`${called("set_linear_workspace_settings")}?.team === "POR"`, "the link saved");
      await view.until(says("#workspace-linear", "Portail (POR)"), "the link");
      await view.evaluate(`${query("#workspace-linear")}.scrollIntoView({ block: "center" })`);
    },
  },
];
