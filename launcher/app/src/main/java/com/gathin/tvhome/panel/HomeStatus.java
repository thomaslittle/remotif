package com.gathin.tvhome.panel;

/** Read-only presentation of independent Android Home facts. Never infer selection from routing. */
final class HomeStatus {
    final String role, resolver;
    final boolean serviceEnabled, serviceConnected, resolverIsRemotif;
    HomeStatus(String role, String resolver, boolean enabled, boolean connected, boolean resolved) {
        this.role=role; this.resolver=resolver;
        serviceEnabled=enabled; serviceConnected=connected; resolverIsRemotif=resolved;
    }
    String selected() { return role!=null ? role : "Unknown"; }
    String selection() { return "Selected Home: " + selected(); }
    String receipt() {
        return role!=null ? "Home selection saved: " + selected()
                : "Returned from Home settings · selection unavailable";
    }
    String routing() {
        if(serviceConnected) return "Remotif (Home-button service)";
        if(resolverIsRemotif) return "Remotif (Android resolver)";
        if(serviceEnabled) return "Remotif service enabled · connection pending";
        return resolver + " (Android resolver)";
    }
    String details() { return "Android resolver: " + resolver + "\nHome button: " + routing(); }
}
