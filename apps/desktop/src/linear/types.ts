// The Linear page's data, as the bridge gives it (ffi/src/linear.rs, linear_edit.rs): camelCase,
// words already in the interface's language.

import type { SessionState } from "../types";

// MARK: - An issue

/** Linear's category of a state: what its column and its cards look like. */
export type LinearStateKind = "triage" | "backlog" | "unstarted" | "started" | "completed" | "canceled" | "other";

export type LinearPriority = "none" | "urgent" | "high" | "medium" | "low";

export interface LinearLabel {
  name: string;
  /** `#rrggbb`, like every colour here: Linear's. */
  color: string;
}

/** A member of a Linear workspace, or the integration that wrote a comment (an empty id then). */
export interface LinearPerson {
  id: string;
  name: string;
  /** « CD ». */
  initials: string;
  color: string;
}

/** A workspace of Mirador an issue could go to. */
export interface LinearWorkspaceChoice {
  id: number;
  name: string;
  client: string | null;
}

export interface LinearIssueView {
  /** Linear's, for the commands. */
  id: string;
  /** « ELO-142 ». */
  identifier: string;
  title: string;
  url: string;
  /** Its column's key. */
  column: string;
  /** « Todo », « In Progress ». */
  stateLabel: string;
  stateKind: LinearStateKind;
  stateColor: string;
  /** The workspace it goes to; null: to choose. */
  workspaceId: number | null;
  workspaceName: string | null;
  /** Why this workspace: « Projet Portail client », « Workspace à choisir ». */
  routeLabel: string;
  /** Without a workspace: the likeliest ones first. */
  choices: LinearWorkspaceChoice[];
  /** The session linked to the issue. */
  sessionId: string | null;
  sessionState: SessionState | null;
  /** « En cours », « Session attendue », « PR #12 »; null without a session nor a pull request. */
  statusLabel: string | null;
  pullRequestUrl: string | null;
  teamName: string;
  teamKey: string;
  teamColor: string | null;
  projectName: string | null;
  projectColor: string | null;
  /** Its Linear workspace, when several are read. */
  organizationName: string | null;
  assignee: LinearPerson | null;
  labels: LinearLabel[];
  priority: LinearPriority;
  /** « Haute ». */
  priorityLabel: string | null;
  urgent: boolean;
  /** « Pour le 12 décembre », « En retard, 3 décembre ». */
  dueLabel: string | null;
  overdue: boolean;
  /** « il y a 2 h ». */
  updatedLabel: string;
  /** Open and without a session: « Lancer » is offered. */
  canLaunch: boolean;
  /** The columns its team has: where it can go. */
  columns: string[];
}

/** An issue named by another: its parent, a sub-issue. */
export interface LinearRelatedIssue {
  id: string;
  identifier: string;
  title: string;
  url: string;
  stateLabel: string;
  stateKind: LinearStateKind;
  stateColor: string;
}

export interface LinearComment {
  id: string;
  author: LinearPerson;
  /** Markdown. */
  body: string;
  atLabel: string;
}

/** A pull request, a design, a link. */
export interface LinearAttachment {
  title: string;
  subtitle: string | null;
  url: string;
}

export interface LinearIssueDetail {
  issue: LinearIssueView;
  /** Markdown; empty without one. */
  description: string;
  /** « Créée le 3 décembre par Camille ». */
  createdLabel: string;
  updatedLabel: string;
  parent: LinearRelatedIssue | null;
  children: LinearRelatedIssue[];
  /** Oldest first. */
  comments: LinearComment[];
  /** Linear has older ones. */
  moreComments: boolean;
  attachments: LinearAttachment[];
}

// MARK: - The page

export type LinearSort = "updated" | "priority" | "dueDate" | "team";

/** What the user chose to see: the options' ids; empty lists: all. */
export interface LinearShown {
  organizations: string[];
  teams: string[];
  projects: string[];
  labels: string[];
  assignees: string[];
  sort: LinearSort;
  /** As typed. */
  search: string;
  /** The keys of the columns not shown; they are not read. */
  hiddenColumns: string[];
}

export type LinearFacetKind = "organization" | "team" | "project" | "label" | "assignee";

/** A choice of a filter or of a menu. */
export interface LinearFacetOption {
  id: string;
  title: string;
  /** A team's key, « ELO ». */
  detail: string | null;
  /** Its Linear workspace, when several are read. */
  section: string | null;
  color: string | null;
  /** A member's. */
  initials: string | null;
  selected: boolean;
}

export interface LinearFacet {
  kind: LinearFacetKind;
  /** « Équipe ». */
  title: string;
  /** « Produit », « 2 équipes ». */
  label: string;
  active: boolean;
  options: LinearFacetOption[];
}

/** A column: a state of the teams' workflows (the states of one name merged). */
export interface LinearColumnView {
  key: string;
  title: string;
  kind: LinearStateKind;
  color: string;
  /** « Aucune issue. », « Lecture… ». */
  emptyLabel: string;
  issues: LinearIssueView[];
  /** Linear has more. */
  more: boolean;
  loading: boolean;
}

export interface LinearColumnOption {
  key: string;
  title: string;
  kind: LinearStateKind;
  color: string;
  shown: boolean;
}

export interface LinearBoardView {
  /** A key is saved (or the keychain is still being read). */
  connected: boolean;
  /** « Issues lues il y a 2 min. » */
  subtitle: string;
  /** The last reading failed: the issues shown are the previous reading's. */
  error: string | null;
  syncing: boolean;
  /** Those shown. */
  columns: LinearColumnView[];
  /** All of them. */
  columnOptions: LinearColumnOption[];
  /** For the sidebar, whatever the filters. */
  toLaunchCount: number;
  facets: LinearFacet[];
  sorts: Array<{ sort: LinearSort; title: string }>;
  /** Without a key. */
  emptyTitle: string;
  emptyMessage: string;
}

/** Whether a key is saved; `unknown` until the keychain is read. */
export interface LinearKeyStatus {
  state: "unknown" | "absent" | "present";
  /** « Connecté à Atelier Nord et Studio Bleu. » */
  label: string;
  error: string | null;
}

/** A Linear workspace whose key is saved. */
export interface LinearConnectionView {
  id: string;
  name: string;
  /** « Clé enregistrée pour Camille. » */
  label: string;
  error: string | null;
}

/** What every place that speaks of Linear reads at each new state (src-tauri/src/linear.rs). */
export interface LinearPageView {
  board: LinearBoardView;
  /** The user's issues left to launch, the most pressing first. */
  assigned: LinearIssueView[];
  key: LinearKeyStatus;
  connections: LinearConnectionView[];
}

// MARK: - Changing and creating

/** The menus of an issue: an option's id goes back to the command that changes it. */
export interface LinearIssueChoices {
  priorities: LinearFacetOption[];
  assignees: LinearFacetOption[];
}

export interface LinearNewIssueChoices extends LinearIssueChoices {
  /** The one to create the issue in is `selected`; empty while no team is read. */
  teams: LinearFacetOption[];
}

/** An issue to create; the ids are those of the options picked. */
export interface LinearNewIssue {
  team: string;
  title: string;
  /** Markdown. */
  description: string;
  priority: string;
  project: string | null;
  assignee: string;
}

/** An issue about to be launched: what the new task's field starts with. */
export interface LinearIssueTask {
  issueId: string;
  /** « ELO-142 ». */
  identifier: string;
  title: string;
  /** The request, for the user to change and send. */
  request: string;
  /** The workspace it goes to; null: the user picks. */
  workspaceId: number | null;
  /** The branch of its copy: Linear then follows the pull request by itself. */
  branch: string | null;
}

/** What « Nouvelle issue » starts with. */
export interface LinearNewIssueSeed {
  title: string;
  /** Markdown. */
  description: string;
  workspaceId: number | null;
}

// MARK: - A workspace's settings

/** A choice of « Relié à »: a Linear workspace, or one of its teams (its key; empty: all). */
export interface LinearLinkOption {
  organization: string;
  section: string;
  team: string;
  title: string;
  selected: boolean;
}

export interface LinearProjectOption {
  organization: string;
  section: string;
  name: string;
  selected: boolean;
}

/** An empty text: nothing chosen. */
export interface LinearWorkspaceSettings {
  workspaceId: number;
  organization: string;
  team: string;
  project: string;
  label: string;
  /** « Atelier Nord, Produit (ELO) », « ELO (mirador.json) », « Rien ». */
  linkLabel: string;
  /** The user linked it: « Délier » is offered. */
  linked: boolean;
  links: LinearLinkOption[];
  projectLabel: string;
  projects: LinearProjectOption[];
  /** What applies while the field is empty. */
  labelPlaceholder: string;
}
