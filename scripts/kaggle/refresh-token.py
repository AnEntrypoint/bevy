from datetime import datetime, timedelta, timezone

from kaggle.api.kaggle_api_extended import KaggleApi
from kagglesdk.kaggle_creds import KaggleCredentials

MARGIN = timedelta(minutes=10)

with KaggleApi.build_kaggle_client_with_params(args=[]) as client:
    creds = KaggleCredentials.load(client=client)
    if creds is None:
        print("no OAuth credentials file; nothing to refresh")
    elif creds._access_token_expiration and creds._access_token_expiration > datetime.now(timezone.utc) + MARGIN:
        print("access token valid until " + creds._access_token_expiration.isoformat())
    else:
        creds.refresh_access_token()
        print("access token refreshed, valid until " + creds._access_token_expiration.isoformat())
