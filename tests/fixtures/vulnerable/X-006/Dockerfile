# shellguard-fixture: rule=X-006 expect=fire also=X-002
# The token is written in one RUN and deleted in a later one: it stays in the earlier layer.
FROM node:22-slim
ARG NPM_TOKEN
RUN echo "//registry.npmjs.org/:_authToken=${NPM_TOKEN}" > /root/.npmrc
RUN npm ci
RUN rm /root/.npmrc
USER app
