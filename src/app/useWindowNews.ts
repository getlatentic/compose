import { useEffect } from "react";
import { subscribeToWindowNews } from "../lib/ipc/windowsClient";
import { takeInNews } from "./windowNews";
import { useWorkspaceStore } from "./workspaceStore";

/** Keeps this window in step with the others. */
export function useWindowNews(): void {
  useEffect(function hearTheOtherWindows() {
    const subscribed = subscribeToWindowNews((news) => {
      takeInNews(news, useWorkspaceStore.setState, useWorkspaceStore.getState).catch((error: unknown) =>
        console.error(`Failed to take in ${news.kind} news:`, error),
      );
    });
    return function stopHearing() {
      void subscribed.then((stop) => stop());
    };
  }, []);
}
