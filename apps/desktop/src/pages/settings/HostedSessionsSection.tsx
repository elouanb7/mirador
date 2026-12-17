// « Sans éditeur » (Éditeurs, the Mac's `CursorTab`): the trial of sessions Mirador runs itself,
// off by default. The chat then offers « Lancer dans Mirador »: the real Claude Code, in a
// terminal Mirador keeps; each message there is typed and sent by the user.
import type { SettingsView } from "../../types";
import { Group, Help, Row, RowText, Section } from "../../components/Layout";
import { Toggle } from "../../components/Toggle";
import { t } from "../../i18n";
import { HOSTED_SESSIONS_SUBTITLE, HOSTED_SESSIONS_TITLE } from "../SettingsSearch";

export function HostedSessionsSection(props: {
  settings: SettingsView;
  /** The default editor's name (« Cursor »), the one « Reprendre dans … » opens. */
  editorLabel: string;
  /** The sessions go on when Mirador quits (Linux; `sessionsOutliveMirador`). */
  outlive: boolean;
  change: (edit: Partial<SettingsView>) => void;
}) {
  return (
    <Section title={t("Sans éditeur")}>
      <Group>
        <Row>
          <RowText title={t(HOSTED_SESSIONS_TITLE)} subtitle={t(HOSTED_SESSIONS_SUBTITLE)} />
          <Toggle
            label={t(HOSTED_SESSIONS_TITLE)}
            checked={props.settings.hostedSessions}
            onChange={(hostedSessions) => props.change({ hostedSessions })}
          />
        </Row>
      </Group>
      <Help>
        {props.outlive
          ? t(
              "Le chat propose « Lancer dans Mirador » à côté de l’éditeur : Claude Code, celui installé sur cet ordinateur, démarre dans le projet, dans un terminal que Mirador garde pour lui ; la conversation se suit et se poursuit dans le chat. Mirador n’écrit dans ce terminal que les messages envoyés depuis le chat, et les touches des boutons cliqués. Ces sessions continuent quand Mirador quitte ou se met à jour, et reviennent à son ouverture ; « Quitter et arrêter les sessions », dans le menu de l’icône, les arrête. « Reprendre dans {0} » arrête la session puis rouvre sa conversation dans l’éditeur.",
              props.editorLabel,
            )
          : t(
              "Le chat propose « Lancer dans Mirador » à côté de l’éditeur : Claude Code, celui installé sur cet ordinateur, démarre dans le projet, dans un terminal que Mirador garde pour lui ; la conversation se suit et se poursuit dans le chat. Mirador n’écrit dans ce terminal que les messages envoyés depuis le chat, et les touches des boutons cliqués. Ces sessions s’arrêtent quand Mirador quitte ; « Reprendre dans {0} » arrête la session puis rouvre sa conversation dans l’éditeur.",
              props.editorLabel,
            )}
      </Help>
    </Section>
  );
}
