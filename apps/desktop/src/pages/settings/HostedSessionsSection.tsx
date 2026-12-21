// « Sans éditeur » (Éditeurs, the Mac's `CursorTab`): what « Lancer » does by default. Nothing to
// switch: each task's own menu picks the editor instead.
import { Group, Help, Row, RowText, Section } from "../../components/Layout";
import { t } from "../../i18n";
import { HOSTED_SESSIONS_SUBTITLE, HOSTED_SESSIONS_TITLE } from "../SettingsSearch";

export function HostedSessionsSection(props: {
  /** The default editor's name (« Cursor »), the one « Reprendre dans … » opens. */
  editorLabel: string;
  /** The sessions go on when Mirador quits (Linux; `sessionsOutliveMirador`). */
  outlive: boolean;
}) {
  return (
    <Section title={t("Sans éditeur")}>
      <Group>
        <Row>
          <RowText title={t(HOSTED_SESSIONS_TITLE)} subtitle={t(HOSTED_SESSIONS_SUBTITLE)} />
        </Row>
      </Group>
      <Help>
        {props.outlive
          ? t(
              "« Lancer » démarre Claude Code, celui installé sur cet ordinateur, dans le projet, dans un terminal que Mirador garde pour lui ; la conversation se suit et se poursuit dans le chat. Le menu ⌄ du bouton ouvre l’éditeur à la place, la demande pré-remplie. Mirador n’écrit dans ce terminal que les messages envoyés depuis le chat, et les touches des boutons cliqués. Ces sessions continuent quand Mirador quitte ou se met à jour, et reviennent à son ouverture ; « Quitter et arrêter les sessions », dans le menu de l’icône, les arrête, après une question si Claude y travaille. Leur conversation se reprend aussi dans l’éditeur avec « Reprendre dans {0} ».",
              props.editorLabel,
            )
          : t(
              "« Lancer » démarre Claude Code, celui installé sur cet ordinateur, dans le projet, dans un terminal que Mirador garde pour lui ; la conversation se suit et se poursuit dans le chat. Le menu ⌄ du bouton ouvre l’éditeur à la place, la demande pré-remplie. Mirador n’écrit dans ce terminal que les messages envoyés depuis le chat, et les touches des boutons cliqués. Ces sessions s’arrêtent quand Mirador quitte, après une question si Claude y travaille ; leur conversation est gardée et se reprend dans Mirador, ou dans l’éditeur avec « Reprendre dans {0} ».",
              props.editorLabel,
            )}
      </Help>
    </Section>
  );
}
