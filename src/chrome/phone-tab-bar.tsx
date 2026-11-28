import { useEffect, useState } from "react";
import { Ellipsis, Settings as SettingsIcon, X } from "lucide-react";
import { ParentalPinModal } from "@/components/parental-pin-modal";
import { useT } from "@/lib/i18n";
import { useParental } from "@/lib/parental";
import { useSettings } from "@/lib/settings";
import { usePreviewNavCustomization } from "@/lib/theme-preview";
import { useView, type View } from "@/lib/view";
import { applyNavCustomization, useAvailableNavItems, type NavItem } from "@/chrome/nav-items";

/** Tabs that fit a phone's width beside More. The rest follow the user's nav order in the sheet. */
const PRIMARY_TABS = 4;

/**
 * The phone app's navigation: the sidebar's destinations as a bottom tab bar.
 * It reads the same items, order, hiding and parental locks as every desktop
 * layout, so customising navigation in Settings carries over unchanged.
 */
export function PhoneTabBar() {
  const t = useT();
  const { view, setView, chromeHidden } = useView();
  const { locked, unlock, hiddenTabs } = useParental();
  const { settings } = useSettings();
  const [pinFor, setPinFor] = useState<View | null>(null);
  const [moreOpen, setMoreOpen] = useState(false);

  // Bottom-anchored chrome (the music dock) sits above the bar while it shows.
  useEffect(() => {
    const root = document.documentElement;
    if (chromeHidden) {
      root.style.removeProperty("--harbor-phone-tabbar");
      return;
    }
    root.style.setProperty(
      "--harbor-phone-tabbar",
      "calc(4rem + env(safe-area-inset-bottom, 0px))",
    );
    return () => {
      root.style.removeProperty("--harbor-phone-tabbar");
    };
  }, [chromeHidden]);

  const items = applyNavCustomization(
    useAvailableNavItems(),
    usePreviewNavCustomization(settings.navCustomization),
  );
  const visible = items.filter((it) => {
    if (it.id === "kids") return false;
    if (it.view === "vod" && !settings.showPlaylistsTab) return false;
    if (it.hideKey && settings.hideContent[it.hideKey]) return false;
    if (it.parentalKey && locked && hiddenTabs[it.parentalKey]) return false;
    return true;
  });
  const primary = visible.slice(0, PRIMARY_TABS);
  const overflow = visible.slice(PRIMARY_TABS);
  // Settings stays reachable even when the nav customisation leaves it out.
  const settingsInNav = visible.some((it) => it.view === "settings");
  const moreActive =
    (view === "settings" && !settingsInNav) || overflow.some((it) => it.view === view);

  const navigate = (it: NavItem) => {
    setMoreOpen(false);
    if (it.parentalKey && locked && hiddenTabs[it.parentalKey]) {
      setPinFor(it.view);
      return;
    }
    setView(it.view);
  };

  return (
    <>
      <nav
        aria-hidden={chromeHidden}
        data-phone-tab-bar
        className={`fixed inset-x-0 bottom-0 z-40 border-t border-edge-soft bg-surface/95 backdrop-blur-xl transition-opacity duration-200 ${chromeHidden ? "pointer-events-none opacity-0" : "opacity-100"}`}
        style={{ paddingBottom: "env(safe-area-inset-bottom, 0px)" }}
      >
        <div className="flex h-16 items-stretch">
          {primary.map((it) => (
            <TabButton
              key={it.id}
              label={t(it.label)}
              active={view === it.view}
              onClick={() => navigate(it)}
            >
              {it.render(view === it.view)}
            </TabButton>
          ))}
          <TabButton
            label={t("More")}
            active={moreActive || moreOpen}
            onClick={() => setMoreOpen((open) => !open)}
          >
            <Ellipsis size={26} strokeWidth={2.2} />
          </TabButton>
        </div>
      </nav>
      {moreOpen && (
        <div
          className="fixed inset-0 z-[45] flex flex-col justify-end bg-black/50"
          onClick={() => setMoreOpen(false)}
        >
          <div
            role="dialog"
            aria-label={t("More")}
            className="max-h-[75vh] overflow-y-auto rounded-t-3xl border-t border-edge bg-surface px-4 pt-3"
            style={{ paddingBottom: "calc(1rem + env(safe-area-inset-bottom, 0px))" }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mb-2 flex items-center justify-between">
              <span className="text-sm font-semibold text-ink-muted">{t("More")}</span>
              <button
                type="button"
                aria-label={t("Close")}
                className="flex h-10 w-10 items-center justify-center rounded-full text-ink-muted"
                onClick={() => setMoreOpen(false)}
              >
                <X size={20} />
              </button>
            </div>
            <div className="grid grid-cols-3 gap-2">
              {overflow.map((it) => (
                <SheetButton
                  key={it.id}
                  label={t(it.label)}
                  active={view === it.view}
                  onClick={() => navigate(it)}
                >
                  {it.render(view === it.view)}
                </SheetButton>
              ))}
              {!settingsInNav && (
                <SheetButton
                  label={t("Settings")}
                  active={view === "settings"}
                  onClick={() => {
                    setMoreOpen(false);
                    setView("settings");
                  }}
                >
                  <SettingsIcon size={26} strokeWidth={2.2} />
                </SheetButton>
              )}
            </div>
          </div>
        </div>
      )}
      {pinFor !== null && (
        <ParentalPinModal
          mode={{
            kind: "unlock",
            onUnlock: () => {
              const v = pinFor;
              setPinFor(null);
              if (v) setView(v);
            },
            onCancel: () => setPinFor(null),
          }}
          verify={unlock}
        />
      )}
    </>
  );
}

function TabButton({
  label,
  active,
  onClick,
  children,
}: {
  label: string;
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={`flex min-w-0 flex-1 flex-col items-center justify-center gap-0.5 outline-none focus-visible:ring-2 focus-visible:ring-accent ${active ? "text-ink" : "text-ink-muted"}`}
    >
      <span className="flex h-7 w-7 items-center justify-center [&_svg]:h-6 [&_svg]:w-6">
        {children}
      </span>
      <span className="max-w-full truncate px-1 text-[11px] font-medium">{label}</span>
    </button>
  );
}

function SheetButton({
  label,
  active,
  onClick,
  children,
}: {
  label: string;
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={`flex min-h-20 flex-col items-center justify-center gap-1.5 rounded-2xl border outline-none focus-visible:ring-2 focus-visible:ring-accent ${active ? "border-accent bg-elevated text-ink" : "border-edge-soft bg-elevated/60 text-ink-muted"}`}
    >
      <span className="flex h-7 w-7 items-center justify-center [&_svg]:h-6 [&_svg]:w-6">
        {children}
      </span>
      <span className="max-w-full truncate px-1 text-xs font-medium">{label}</span>
    </button>
  );
}
