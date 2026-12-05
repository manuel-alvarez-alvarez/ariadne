//! Opening a pull request, through `gh pr create`.

use super::Github;

impl Github {
    /// `gh pr create --repo <host>/<owner>/<name> --head <head> --base
    /// <base> --title <title> --body <body> [--draft]`: the URL `gh` answers
    /// with. `repo` is `host/owner/name`, which `gh` takes as it is.
    pub async fn open(
        &self,
        repo: &str,
        head: &str,
        base: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<String, String> {
        let mut args = vec![
            "pr", "create", "--repo", repo, "--head", head, "--base", base, "--title", title,
            "--body", body,
        ];
        if draft {
            args.push("--draft");
        }
        self.cli.answer(&args).await
    }
}

impl Github {
    /// Ask GitHub to squash the request when its rules permit the merge.
    pub async fn enable_auto_merge(
        &self,
        repo: &str,
        number: i64,
        title: &str,
    ) -> Result<(), String> {
        let (host, owner, name) = crate::forge::pulls::split_slug(repo)?;
        let output = self
            .cli
            .answer(&[
                "api",
                &format!("repos/{owner}/{name}/pulls/{number}"),
                "--hostname",
                host,
            ])
            .await?;
        let pull: serde_json::Value = serde_json::from_str(&output).map_err(|e| e.to_string())?;
        let id = pull["node_id"]
            .as_str()
            .ok_or("the request has no node id")?;
        let output = self.cli.answer(&["api", "graphql", "--hostname", host, "-f",
            "query=mutation($id: ID!, $headline: String!) { enablePullRequestAutoMerge(input: {pullRequestId: $id, mergeMethod: SQUASH, commitHeadline: $headline}) { pullRequest { id } } }",
            "-f", &format!("id={id}"), "-f", &format!("headline={title}")]).await?;
        let value: serde_json::Value = serde_json::from_str(&output).map_err(|e| e.to_string())?;
        if value["data"]["enablePullRequestAutoMerge"]["pullRequest"]["id"].as_str() != Some(id) {
            return Err(format!("GitHub refused auto-merge: {output}"));
        }
        Ok(())
    }
}
