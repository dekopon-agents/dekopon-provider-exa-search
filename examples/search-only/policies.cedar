@id("prompt-reader")
permit(principal == Dekopon::Principal::"researcher",
       action == Dekopon::Action::"agent.prompt",
       resource == Dekopon::Agent::"reader")
when { context.via == "gateway" };

@id("reader-search")
permit(principal == Dekopon::Principal::"researcher",
       action == Dekopon::Action::"exa.search",
       resource == Dekopon::Provider::"exa")
when { context.via == "gateway" && context.agent == "reader" };
