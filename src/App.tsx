import { useEffect } from "react";
import { useShortcuts } from "./hooks/useShortcuts";
import { FilePanel } from "./components/FilePanel";
import { NeedsYouDrawer } from "./components/NeedsYouDrawer";
import { Rail } from "./components/Rail";
import { TitleBar } from "./components/TitleBar";
import * as api from "./lib/api";
import { useDesks } from "./store/useDesks";
import { useAchievements } from "./store/useAchievements";
import { useProfile } from "./store/useProfile";
import { useRecord } from "./store/useRecord";
import { useSchedules } from "./store/useSchedules";
import { useSearch } from "./store/useSearch";
import { useStore } from "./store/useStore";
import { ScheduleSheet } from "./components/ScheduleSheet";
import { SuggestionPopup } from "./components/SuggestionPopup";
import { AchievementsView } from "./views/AchievementsView";
import { ActivityView } from "./views/ActivityView";
import { CaptureSheet } from "./views/CaptureSheet";
import { DesksView } from "./views/DesksView";
import { FocusView } from "./views/FocusView";
import { HomeView } from "./views/HomeView";
import { ImportView } from "./views/ImportView";
import { OverviewView } from "./views/OverviewView";
import { SchedulesView } from "./views/SchedulesView";
import { SearchView } from "./views/SearchView";
import { SettingsView } from "./views/SettingsView";
import { SpaceView } from "./views/SpaceView";
import { TaskDetail } from "./views/TaskDetail";
import { TaskPage } from "./views/TaskPage";
import { TasksView } from "./views/TasksView";
import { WelcomeSheet } from "./views/WelcomeSheet";
import { WhatsNewView } from "./views/WhatsNewView";

/** Screens that show the record; the file panel lives beside them, the old detail panel does not. */
const RECORD_VIEWS = new Set(["home", "space", "overview", "whatsnew", "desks", "task", "search", "achievements"]);

/** Search and Achievements read the record on their own; reload whichever is on screen. */
function refreshScreens() {
  const view = useStore.getState().view;
  if (view === "search") void useSearch.getState().run();
  if (view === "achievements") void useAchievements.getState().load();
}

export default function App() {
  const view = useStore((s) => s.view);
  const selectedId = useStore((s) => s.selectedId);
  const loadAll = useStore((s) => s.loadAll);
  const loadSettings = useStore((s) => s.loadSettings);
  const probeProvider = useStore((s) => s.probeProvider);
  const theme = useStore((s) => s.settings?.settings.theme ?? "system");
  const error = useStore((s) => s.error);
  const setError = useStore((s) => s.setError);
  const fileOpen = useRecord((s) => s.file !== null);
  useShortcuts();

  useEffect(() => {
    void loadAll();
    void loadSettings().then(() => probeProvider());
    void useRecord.getState().loadHome();
    void useDesks.getState().load();
    void useSchedules.getState().load();
    void useProfile.getState().load();
  }, [loadAll, loadSettings, probeProvider]);

  // Front desk events and record changes come from the back end (or the browser mock).
  useEffect(() => {
    const offDesk = api.onDeskEvent((e) => useDesks.getState().onEvent(e));
    const offRecord = api.onRecordChanged(() => {
      useRecord.getState().refresh();
      void useSchedules.getState().load();
      refreshScreens();
      void loadAll();
    });
    return () => {
      offDesk();
      offRecord();
    };
  }, [loadAll]);

  // Claude Code (through `unpack --mcp`) and the command-line modes write to the
  // same database; pick up their changes whenever the window comes back.
  useEffect(() => {
    const onFocus = () => {
      void loadAll();
      void loadSettings();
      const { view, refreshActivity } = useStore.getState();
      if (view === "activity") void refreshActivity();
      useRecord.getState().refresh();
      refreshScreens();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadAll, loadSettings]);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "light" || theme === "dark") root.setAttribute("data-theme", theme);
    else root.removeAttribute("data-theme");
  }, [theme]);

  useEffect(() => {
    if (!error) return;
    const t = setTimeout(() => setError(null), 6000);
    return () => clearTimeout(t);
  }, [error, setError]);

  const recordView = RECORD_VIEWS.has(view);
  const side = recordView ? (fileOpen ? "has-file" : "") : selectedId ? "has-detail" : "";

  return (
    <div className="shell">
      <TitleBar />
      <div className={`app ${side}`}>
      <Rail />
      <main className="main">
        {view === "home" && <HomeView />}
        {view === "space" && <SpaceView />}
        {view === "overview" && <OverviewView />}
        {view === "whatsnew" && <WhatsNewView />}
        {view === "desks" && <DesksView />}
        {view === "task" && <TaskPage />}
        {view === "search" && <SearchView />}
        {view === "achievements" && <AchievementsView />}
        {view === "focus" && <FocusView />}
        {view === "tasks" && <TasksView />}
        {view === "schedules" && <SchedulesView />}
        {view === "activity" && <ActivityView />}
        {view === "settings" && <SettingsView />}
        {view === "import" && <ImportView />}
        {error && (
          <div className="error" role="alert" style={{ position: "fixed", bottom: 16, left: 72, right: 16, zIndex: 30 }}>
            {error}
          </div>
        )}
      </main>
      {!recordView && selectedId && <TaskDetail key={selectedId} id={selectedId} />}
      {recordView && fileOpen && <FilePanel />}
      <CaptureSheet />
      <WelcomeSheet />
      <ScheduleSheet />
      <SuggestionPopup />
      </div>
      <NeedsYouDrawer />
    </div>
  );
}
