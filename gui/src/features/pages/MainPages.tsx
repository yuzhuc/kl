import { useAppStore } from "../../state/appStore";
import AutomationPage from "./AutomationPage";
import ChatPage, { type ChatPageProps } from "./ChatPage";
import LibraryPage from "./LibraryPage";
import PluginsPage from "./PluginsPage";
import ProjectsPage from "./ProjectsPage";
import ReviewPage from "./ReviewPage";

export default function MainPages(props: ChatPageProps) {
  const page = useAppStore((state) => state.page);
  switch (page) {
    case "library": return <LibraryPage />;
    case "plugins": return <PluginsPage />;
    case "review": return <ReviewPage />;
    case "projects": return <ProjectsPage />;
    case "automation": return <AutomationPage />;
    default: return <ChatPage {...props} />;
  }
}
