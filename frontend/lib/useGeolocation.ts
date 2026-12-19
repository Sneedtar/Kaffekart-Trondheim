"use client";

import { useCallback, useState } from "react";

export interface GeoState {
  position: { lat: number; lng: number } | null;
  loading: boolean;
  error: string | null;
}

export function useGeolocation() {
  const [state, setState] = useState<GeoState>({ position: null, loading: false, error: null });

  const locate = useCallback(() => {
    if (typeof navigator === "undefined" || !navigator.geolocation) {
      setState({ position: null, loading: false, error: "Nettleseren din støtter ikke posisjon." });
      return;
    }
    setState((s) => ({ ...s, loading: true, error: null }));
    navigator.geolocation.getCurrentPosition(
      (pos) =>
        setState({
          position: { lat: pos.coords.latitude, lng: pos.coords.longitude },
          loading: false,
          error: null,
        }),
      (err) =>
        setState({
          position: null,
          loading: false,
          error:
            err.code === err.PERMISSION_DENIED
              ? "Du har ikke gitt tilgang til posisjon. Velg en bydel i stedet."
              : "Fant ikke posisjonen din. Prøv igjen eller velg en bydel.",
        }),
      { enableHighAccuracy: true, timeout: 10000, maximumAge: 60000 },
    );
  }, []);

  const setManual = useCallback((lat: number, lng: number) => {
    setState({ position: { lat, lng }, loading: false, error: null });
  }, []);

  return { ...state, locate, setManual };
}
